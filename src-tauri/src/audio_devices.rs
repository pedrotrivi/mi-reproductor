//! Enumeración de dispositivos de audio de salida (render endpoints) vía WASAPI.
//!
//! Sustituye a `audio-device-list` de mpv: pedir esa propiedad como `node` a
//! través de `libmpv-wrapper` provoca un `STATUS_ACCESS_VIOLATION` en Windows
//! (el wrapper desreferencia mal el nodo anidado). Aquí se lee la lista
//! directamente de Core Audio y se devuelve en la misma forma que la propiedad
//! de mpv: `name` = identificador del endpoint (lo que acepta `audio-device`),
//! `description` = nombre amigable para el usuario.

use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::{
    eRender, DEVICE_STATE_ACTIVE, IMMDevice, IMMDeviceCollection, IMMDeviceEnumerator,
    MMDeviceEnumerator,
};
use windows::Win32::System::Com::StructuredStorage::{
    PropVariantClear, PropVariantToStringAlloc,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;

use crate::mpv_controller::AudioDevice;

/// Convierte un `PWSTR` (asignado con `CoTaskMemAlloc`) en `String` y lo libera.
unsafe fn pwstr_into_string(ptr: windows::core::PWSTR) -> String {
    let value = unsafe { ptr.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(ptr.0 as *const core::ffi::c_void)) };
    value
}

/// Nombre amigable de un endpoint (propiedad `PKEY_Device_FriendlyName`).
fn friendly_name(device: &IMMDevice) -> Option<String> {
    let store: IPropertyStore = unsafe { device.OpenPropertyStore(STGM_READ) }.ok()?;
    let mut prop = unsafe { store.GetValue(&PKEY_Device_FriendlyName) }.ok()?;
    let value = unsafe { PropVariantToStringAlloc(&prop) }.ok()?;
    let string = unsafe { pwstr_into_string(value) };
    unsafe { PropVariantClear(&mut prop) }.ok();
    (!string.is_empty()).then_some(string)
}

/// Lista los endpoints de salida (`eRender`) activos del sistema.
pub fn list_render_endpoints() -> Result<Vec<AudioDevice>, String> {
    // Asegura que el hilo tenga un apartamento COM. Si ya lo tiene (STA de la
    // UI de Tauri), devuelve RPC_E_CHANGED_MODE y se sigue igual.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
            .map_err(|err| format!("no pude crear el enumerador de audio: {err}"))?;

    let collection: IMMDeviceCollection =
        unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }
            .map_err(|err| format!("no pude enumerar los dispositivos de audio: {err}"))?;

    let count = unsafe { collection.GetCount() }
        .map_err(|err| format!("no pude contar los dispositivos de audio: {err}"))?;

    let mut out = Vec::with_capacity(count as usize);
    for index in 0..count {
        let device = unsafe { collection.Item(index) }
            .map_err(|err| format!("no pude leer el dispositivo {index}: {err}"))?;
        let id = unsafe { device.GetId() }
            .map_err(|err| format!("no pude leer el identificador del dispositivo {index}: {err}"))?;
        let full_id = unsafe { pwstr_into_string(id) };
        // mpv reporta el id sin el prefijo "{0.0.0.00000000}." y es justo lo que
        // acepta `audio-device`. Guardamos exactamente ese valor para que la
        // selección encaje siempre con lo que mpv espera.
        let name = crate::settings::normalize_audio_device(&full_id);
        let description = friendly_name(&device).unwrap_or_else(|| name.clone());
        eprintln!("[audio] salida detectada: {name}  ({description})");
        out.push(AudioDevice { name, description });
    }
    Ok(out)
}

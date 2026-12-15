//! Configuración de libmpv a través del plugin oficial `tauri-plugin-libmpv`.
//!
//! El plugin incrusta el vídeo en la ventana de Tauri (inyecta `wid=<HWND>`),
//! así que aquí solo construimos el perfil "cine en casa" (HDR/DV + passthrough
//! + caché RAM) y exponemos las operaciones sobre `app.mpv()`.
//!
//! Requiere `libmpv-wrapper.dll` y `libmpv-2.dll` en `src-tauri/lib/`.

use indexmap::IndexMap;
use serde::Serialize;
use serde_json::json;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tauri_plugin_libmpv::{MpvConfig, MpvExt};

/// Etiqueta de la ventana donde se incrusta mpv (definida en `tauri.conf.json`).
pub const WINDOW: &str = "main";

/// Modo Ahorro de Datos: precarga máxima en memoria.
///
/// Con un remux de 60 GB, los 512 MiB por defecto son cientos de megas
/// descargados antes de ver el primer minuto; 32 MiB bastan para no cortar.
pub const DATA_SAVER_MAX_BYTES: &str = "32MiB";
/// Modo Ahorro de Datos: segundos que mpv adelanta por la red.
pub const DATA_SAVER_READAHEAD_SECS: &str = "15";

/// Modo de salida de audio elegido en Ajustes (→ `audio-channels`/`audio-spdif`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpeakerLayout {
    /// mpv negocia los canales con el receptor (`auto-safe`).
    #[default]
    Auto,
    Stereo,
    Surround51,
    Surround71,
    /// Bitstream al AVR: no se decodifica ni se aplica DSP.
    Passthrough,
}

impl SpeakerLayout {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "stereo" => Some(Self::Stereo),
            "5.1" => Some(Self::Surround51),
            "7.1" => Some(Self::Surround71),
            "passthrough" => Some(Self::Passthrough),
            _ => None,
        }
    }

    /// Identificador que se guarda en `settings.json`.
    pub fn id(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Stereo => "stereo",
            Self::Surround51 => "5.1",
            Self::Surround71 => "7.1",
            Self::Passthrough => "passthrough",
        }
    }

    /// Valor de `audio-channels`.
    pub fn channels(self) -> &'static str {
        match self {
            Self::Auto | Self::Passthrough => "auto-safe",
            Self::Stereo => "stereo",
            Self::Surround51 => "5.1",
            Self::Surround71 => "7.1",
        }
    }

    /// Valor de `audio-spdif`: códecs que salen sin decodificar.
    pub fn spdif(self) -> &'static str {
        match self {
            Self::Passthrough => "ac3,eac3,dts,dts-hd,truehd",
            _ => "",
        }
    }
}

/// Exclusividad WASAPI de la salida de audio (controla `audio-exclusive`).
///
/// El bitstream (passthrough) necesita el dispositivo en exclusiva: en modo
/// compartido Windows remuestrea y el AVR no recibe el AC3/DTS/TrueHD tal cual.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AudioExclusive {
    /// Exclusivo solo en passthrough (recomendado).
    #[default]
    Auto,
    /// Siempre exclusivo: menor latencia y sin remuestreo, aunque la salida
    /// queda ocupada por el reproductor mientras reproduce.
    Always,
    /// Nunca exclusivo: modo compartido, máxima compatibilidad (sin bitstream).
    Never,
}

impl AudioExclusive {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "always" | "yes" | "exclusive" => Some(Self::Always),
            "never" | "no" | "shared" => Some(Self::Never),
            _ => None,
        }
    }

    /// Identificador que se guarda en `settings.json`.
    pub fn id(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Always => "always",
            Self::Never => "never",
        }
    }

    /// Valor real de `audio-exclusive` según el diseño de altavoces elegido.
    pub fn resolve(self, layout: SpeakerLayout) -> &'static str {
        match self {
            Self::Always => "yes",
            Self::Never => "no",
            Self::Auto => {
                if layout == SpeakerLayout::Passthrough {
                    "yes"
                } else {
                    "no"
                }
            }
        }
    }
}

/// Preset de ecualización por defecto (se aplica al arrancar y en caliente).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EqPreset {
    /// Sin filtros: el audio sale tal cual.
    #[default]
    Standard,
    Cinema,
    Voice,
    Music,
}

impl EqPreset {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "standard" => Some(Self::Standard),
            "cinema" => Some(Self::Cinema),
            "voice" => Some(Self::Voice),
            "music" => Some(Self::Music),
            _ => None,
        }
    }

    /// Identificador que se guarda en `settings.json`.
    pub fn id(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Cinema => "cinema",
            Self::Voice => "voice",
            Self::Music => "music",
        }
    }

    pub fn filter(self) -> &'static str {
        eq_filter_string(self.id())
    }
}

/// Cadena de filtros `af` de libavfilter para cada preset ("" = sin EQ).
pub fn eq_filter_string(preset: &str) -> &'static str {
    match preset.trim().to_ascii_lowercase().as_str() {
        "cinema" => {
            "equalizer=f=60:t=q:w=1.2:g=4,equalizer=f=120:t=q:w=1.5:g=2,equalizer=f=10000:t=q:w=1.5:g=3"
        }
        "voice" => {
            "highpass=f=85,equalizer=f=2000:t=q:w=1.2:g=5,equalizer=f=3500:t=q:w=1.5:g=3,acompressor=threshold=-20dB:ratio=3:attack=20:release=250"
        }
        "music" => {
            "equalizer=f=80:t=q:w=1.4:g=3.5,equalizer=f=400:t=q:w=1.5:g=-1.5,equalizer=f=6000:t=q:w=1.5:g=2.5,equalizer=f=12000:t=q:w=1.5:g=3.5"
        }
        _ => "",
    }
}

#[derive(Debug, Clone)]
pub struct MpvHomeCinemaProfile {
    pub hardware_decoding: bool,
    pub speaker_layout: SpeakerLayout,
    pub eq_preset: EqPreset,
    /// Exclusividad WASAPI (`auto`, `always` o `never`).
    pub audio_exclusive: AudioExclusive,
    pub cache_size_mib: u32,
    /// Dispositivo de salida (`""` = el de Windows). En Windows suele ser el
    /// nombre WASAPI del HDMI (p. ej. "NVIDIA High Definition Audio") o la TV.
    pub audio_device: String,
    /// Idiomas de audio y subtítulos por defecto (desde Ajustes).
    pub audio_lang: String,
    pub sub_lang: String,
    /// Modo Ahorro de Datos: recorta lo que mpv adelanta por la red.
    pub data_saver: bool,
}

impl Default for MpvHomeCinemaProfile {
    fn default() -> Self {
        Self {
            hardware_decoding: true,
            speaker_layout: SpeakerLayout::Auto,
            eq_preset: EqPreset::Standard,
            audio_exclusive: AudioExclusive::Auto,
            cache_size_mib: 512,
            audio_device: String::new(),
            audio_lang: crate::settings::DEFAULT_AUDIO_LANG.to_string(),
            sub_lang: crate::settings::DEFAULT_SUB_LANG.to_string(),
            data_saver: false,
        }
    }
}

fn opt(map: &mut IndexMap<String, serde_json::Value>, key: &str, value: &str) {
    map.insert(key.to_string(), json!(value));
}

/// Construye la configuración inicial de libmpv (perfil cine en casa).
pub fn build_mpv_config(profile: &MpvHomeCinemaProfile) -> MpvConfig {
    let hwdec = if profile.hardware_decoding {
        "auto-safe"
    } else {
        "no"
    };
    let cache_bytes = format!("{}MiB", profile.cache_size_mib);

    let mut initial_options = IndexMap::new();

    // Incrustación en la ventana y comportamiento base
    opt(&mut initial_options, "idle", "yes");
    opt(&mut initial_options, "keep-open", "yes");
    opt(&mut initial_options, "terminal", "no");
    opt(&mut initial_options, "input-default-bindings", "no");
    opt(&mut initial_options, "input-vo-keyboard", "no");
    opt(&mut initial_options, "osd-level", "0");

    // Vídeo, HDR y Dolby Vision
    opt(&mut initial_options, "vo", "gpu-next");
    opt(&mut initial_options, "gpu-api", "auto");
    opt(&mut initial_options, "hwdec", hwdec);
    opt(&mut initial_options, "target-colorspace-hint", "yes");
    opt(&mut initial_options, "tone-mapping", "bt.2446a");
    opt(&mut initial_options, "hdr-compute-peak", "yes");
    opt(&mut initial_options, "dither-depth", "auto");
    opt(&mut initial_options, "deband", "no");

    // Escalado de alta calidad
    opt(&mut initial_options, "scale", "ewa_lanczossharp");
    opt(&mut initial_options, "cscale", "ewa_lanczossoft");
    opt(&mut initial_options, "dscale", "mitchell");

    // Audio: diseño de altavoces y passthrough (Ajustes → Reproducción)
    let layout = profile.speaker_layout;
    opt(&mut initial_options, "audio-channels", layout.channels());
    opt(&mut initial_options, "audio-spdif", layout.spdif());
    opt(
        &mut initial_options,
        "audio-exclusive",
        profile.audio_exclusive.resolve(layout),
    );
    opt(&mut initial_options, "volume-max", "150");
    // Dispositivo de salida: por defecto mpv sigue al de Windows. Con un HDMI/TV
    // conectado, aquí se fuerza la salida a esa pantalla sin tocar Windows.
    if !profile.audio_device.trim().is_empty() {
        opt(&mut initial_options, "audio-device", profile.audio_device.trim());
    }

    // Ecualización: solo tiene efecto en PCM. Con bitstream decodifica el AVR,
    // así que no se instala ningún filtro.
    if layout != SpeakerLayout::Passthrough {
        let filters = profile.eq_preset.filter();
        if !filters.is_empty() {
            opt(&mut initial_options, "af", filters);
        }
    }

    // Idiomas preferidos (configurables en Ajustes → Reproducción)
    opt(&mut initial_options, "alang", &profile.audio_lang);
    opt(&mut initial_options, "slang", &profile.sub_lang);
    // Arrancar siempre sin subtítulos y sin forzar los de audio coincidente
    opt(&mut initial_options, "sid", "no");
    opt(&mut initial_options, "subs-with-matching-audio", "no");

    // Subtítulos complejos (.ass / .pgs)
    opt(&mut initial_options, "sub-auto", "fuzzy");
    opt(&mut initial_options, "sub-ass-override", "no");
    opt(&mut initial_options, "blend-subtitles", "no");
    opt(&mut initial_options, "sub-fix-timing", "no");

    // Caché RAM y streaming progresivo (HTTP Range). En Modo Ahorro de Datos se
    // recorta a 32 MiB / 15 s: con un archivo de decenas de GB, los 512 MiB por
    // defecto son cientos de megas descargados antes de ver el primer minuto.
    opt(&mut initial_options, "cache", "yes");
    if profile.data_saver {
        opt(&mut initial_options, "demuxer-max-bytes", DATA_SAVER_MAX_BYTES);
        opt(&mut initial_options, "demuxer-max-back-bytes", "16MiB");
        opt(&mut initial_options, "demuxer-readahead-secs", DATA_SAVER_READAHEAD_SECS);
    } else {
        opt(&mut initial_options, "demuxer-max-bytes", &cache_bytes);
        opt(&mut initial_options, "demuxer-max-back-bytes", "128MiB");
        opt(&mut initial_options, "demuxer-readahead-secs", "60");
    }
    opt(&mut initial_options, "cache-pause", "yes");
    opt(&mut initial_options, "cache-pause-wait", "3");
    opt(&mut initial_options, "network-timeout", "15");
    opt(
        &mut initial_options,
        "stream-lavf-o",
        "reconnect=1,reconnect_streamed=1,reconnect_delay_max=5",
    );

    // Sincronización A/V
    opt(&mut initial_options, "video-sync", "audio");
    opt(&mut initial_options, "hr-seek", "yes");
    opt(&mut initial_options, "hr-seek-framedrop", "no");

    MpvConfig {
        initial_options,
        observed_properties: IndexMap::new(),
    }
}

// ---------- Operaciones sobre mpv (vía plugin) ----------

/// Carga un fichero y le asigna un título visible (mpv usaría la URL del proxy).
/// Título que queremos mostrar para el fichero actual: mpv usaría la URL del
/// proxy, así que lo imponemos en cuanto el archivo termina de cargarse.
static DESIRED_TITLE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn stash_title(title: Option<&str>) {
    let value = title.map(str::trim).filter(|title| !title.is_empty()).map(str::to_string);
    if let Ok(mut slot) = DESIRED_TITLE.lock() {
        *slot = value;
    }
}

fn take_title() -> Option<String> {
    DESIRED_TITLE.lock().ok().and_then(|mut slot| slot.take())
}

pub fn load_file(app: &AppHandle, url: &str, title: Option<&str>) -> Result<(), String> {
    stash_title(title);
    // Tras `stop` (volver al catálogo) mpv puede quedarse en pausa: forzamos play
    // antes de cargar para que cada título arranque solo.
    let _ = app.mpv().set_property("pause", &json!(false), WINDOW);
    let args = vec![json!(url), json!("replace")];
    app.mpv()
        .command("loadfile", &args, WINDOW)
        .map_err(|err| err.to_string())
}

/// Detiene la reproducción y libera el vídeo de la ventana (volver al catálogo).
pub fn stop(app: &AppHandle) -> Result<(), String> {
    stash_title(None);
    app.mpv()
        .command("stop", &Vec::new(), WINDOW)
        .map_err(|err| err.to_string())
}

pub fn toggle_pause(app: &AppHandle) -> Result<(), String> {
    let args = vec![json!("pause")];
    app.mpv()
        .command("cycle", &args, WINDOW)
        .map_err(|err| err.to_string())
}

pub fn seek(app: &AppHandle, seconds: f64) -> Result<(), String> {
    let args = vec![json!(seconds), json!("absolute+exact")];
    app.mpv()
        .command("seek", &args, WINDOW)
        .map_err(|err| err.to_string())
}

pub fn set_track(app: &AppHandle, kind: &str, id: i64) -> Result<(), String> {
    let property = match kind {
        "audio" => "aid",
        "sub" => "sid",
        _ => return Err("pista desconocida".into()),
    };
    let value = if id < 0 {
        json!("no")
    } else {
        json!(id.to_string())
    };
    app.mpv()
        .set_property(property, &value, WINDOW)
        .map_err(|err| err.to_string())
}

/// Aplica en caliente el diseño de altavoces y la exclusividad WASAPI.
pub fn apply_speaker_layout(
    app: &AppHandle,
    layout: SpeakerLayout,
    exclusive: AudioExclusive,
) -> Result<(), String> {
    let props = [
        ("audio-channels", layout.channels()),
        ("audio-spdif", layout.spdif()),
        ("audio-exclusive", exclusive.resolve(layout)),
    ];
    for (property, value) in props {
        app.mpv()
            .set_property(property, &json!(value), WINDOW)
            .map_err(|err| format!("no pude ajustar {property}: {err}"))?;
    }
    Ok(())
}

/// Cambia la exclusividad WASAPI en caliente, manteniendo el resto igual.
pub fn apply_audio_exclusive(
    app: &AppHandle,
    layout: SpeakerLayout,
    exclusive: AudioExclusive,
) -> Result<(), String> {
    app.mpv()
        .set_property("audio-exclusive", &json!(exclusive.resolve(layout)), WINDOW)
        .map_err(|err| format!("no pude cambiar el modo exclusivo: {err}"))
}

/// Dispositivo de salida de audio tal y como lo reporta mpv (`audio-device-list`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDevice {
    /// Valor que se pasa a `audio-device` (p. ej. el identificador WASAPI).
    pub name: String,
    /// Nombre legible para el usuario (p. ej. "NVIDIA High Definition Audio").
    pub description: String,
}

/// Cambia el dispositivo de salida en caliente. `""` vuelve al de Windows.
pub fn apply_audio_device(app: &AppHandle, device: &str) -> Result<(), String> {
    let target = if device.trim().is_empty() { "auto" } else { device.trim() };
    let result = app.mpv().set_property("audio-device", &json!(target), WINDOW);
    match &result {
        Ok(()) => eprintln!("[audio] dispositivo aplicado en caliente: {target}"),
        Err(err) => eprintln!("[audio] ERROR aplicando dispositivo {target}: {err}"),
    }
    result.map_err(|err| format!("no pude cambiar el dispositivo de audio: {err}"))
}

/// Instala (o limpia, con `""`) la cadena de filtros de audio en caliente.
pub fn set_audio_filters(app: &AppHandle, filters: &str) -> Result<(), String> {
    app.mpv()
        .set_property("af", &json!(filters), WINDOW)
        .map_err(|err| format!("no pude aplicar la ecualización: {err}"))
}

/// Aplica el Modo Ahorro de Datos al demuxer en caliente.
///
/// Se llama en cada carga (y al cambiar el ajuste): no hace falta reiniciar
/// mpv. `enabled = false` devuelve los valores del perfil «cine en casa».
pub fn apply_data_saver(app: &AppHandle, enabled: bool, cache_size_mib: u32) -> Result<(), String> {
    let (max_bytes, readahead, back_bytes) = if enabled {
        (
            DATA_SAVER_MAX_BYTES.to_string(),
            DATA_SAVER_READAHEAD_SECS,
            "16MiB".to_string(),
        )
    } else {
        (
            format!("{cache_size_mib}MiB"),
            "60",
            "128MiB".to_string(),
        )
    };
    app.mpv()
        .set_property("demuxer-max-bytes", &json!(max_bytes), WINDOW)
        .map_err(|err| format!("no pude limitar la precarga: {err}"))?;
    app.mpv()
        .set_property("demuxer-max-back-bytes", &json!(back_bytes), WINDOW)
        .map_err(|err| format!("no pude limitar la caché hacia atrás: {err}"))?;
    app.mpv()
        .set_property("demuxer-readahead-secs", &json!(readahead), WINDOW)
        .map_err(|err| format!("no pude limitar la lectura anticipada: {err}"))?;
    eprintln!("[datasaver] ahorro de datos {}", if enabled { "activado" } else { "desactivado" });
    Ok(())
}

/// Ajusta una propiedad numérica de mpv. Lista blanca para no romper el reproductor.
pub fn set_float(app: &AppHandle, property: &str, value: f64) -> Result<(), String> {
    if !value.is_finite() {
        return Err("valor no finito".into());
    }
    let clamped = match property {
        "volume" => value.clamp(0.0, 150.0),
        "speed" => value.clamp(0.25, 4.0),
        "sub-delay" | "audio-delay" => value.clamp(-30.0, 30.0),
        other => return Err(format!("propiedad no permitida: {other}")),
    };
    app.mpv()
        .set_property(property, &json!(clamped), WINDOW)
        .map_err(|err| format!("no pude ajustar {property}: {err}"))
}

/// Propiedades de texto que se pueden cambiar en caliente desde Ajustes.
pub fn set_string(app: &AppHandle, property: &str, value: &str) -> Result<(), String> {
    if !matches!(property, "alang" | "slang") {
        return Err(format!("propiedad no permitida: {property}"));
    }
    let value = value.trim();
    if value.is_empty() {
        return Err("indica al menos un idioma".into());
    }
    app.mpv()
        .set_property(property, &json!(value), WINDOW)
        .map_err(|err| format!("no pude ajustar {property}: {err}"))
}

pub fn set_mute(app: &AppHandle, muted: bool) -> Result<(), String> {
    app.mpv()
        .set_property("mute", &json!(muted), WINDOW)
        .map_err(|err| err.to_string())
}

// ---------- Polling de estado hacia el frontend ----------

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PlayerTick {
    time_pos: f64,
    duration: f64,
    paused: bool,
    buffer_percent: f64,
    fps: f64,
    dropped_frames: i64,
    cache_seconds: f64,
    hwdec: String,
    volume: f64,
    muted: bool,
    speed: f64,
    sub_delay: f64,
    filename: String,
    media_title: String,
    video_height: i64,
    video_gamma: String,
    audio_codec: String,
    audio_lang: String,
    audio_channels: String,
    subtitle_lang: String,
    ended: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TrackInfo {
    id: i64,
    kind: String,
    codec: String,
    lang: String,
    title: String,
    selected: bool,
    channels: i64,
    forced: bool,
    is_default: bool,
}

fn get_prop(app: &AppHandle, name: &str, format: &str) -> Option<serde_json::Value> {
    app.mpv()
        .get_property(name.to_string(), format.to_string(), WINDOW)
        .ok()
}

fn as_f64(value: Option<serde_json::Value>) -> f64 {
    value.and_then(|v| v.as_f64()).unwrap_or(0.0)
}

fn as_i64(value: Option<serde_json::Value>) -> i64 {
    value.and_then(|v| v.as_i64()).unwrap_or(0)
}

fn as_bool(value: Option<serde_json::Value>) -> bool {
    value.and_then(|v| v.as_bool()).unwrap_or(false)
}

fn as_string(value: Option<serde_json::Value>) -> String {
    value
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

fn snapshot(app: &AppHandle) -> (PlayerTick, Vec<TrackInfo>) {
    let list = tracks(app);
    let audio = list.iter().find(|track| track.kind == "audio" && track.selected);
    let sub = list.iter().find(|track| track.kind == "sub" && track.selected);

    let cache_seconds = as_f64(get_prop(app, "demuxer-cache-duration", "double")).max(0.0);
    let buffering = as_i64(get_prop(app, "cache-buffering-state", "int64"));
    let buffer_percent = if (0..=100).contains(&buffering) {
        buffering as f64
    } else {
        (cache_seconds / 30.0 * 100.0).clamp(0.0, 100.0)
    };

    let speed = as_f64(get_prop(app, "speed", "double"));
    let tick = PlayerTick {
        time_pos: as_f64(get_prop(app, "time-pos", "double")).max(0.0),
        duration: as_f64(get_prop(app, "duration", "double")).max(0.0),
        paused: as_bool(get_prop(app, "pause", "flag")),
        buffer_percent,
        fps: as_f64(get_prop(app, "estimated-vf-fps", "double")),
        dropped_frames: as_i64(get_prop(app, "decoder-frame-drop-count", "int64")).max(0),
        cache_seconds,
        hwdec: as_string(get_prop(app, "hwdec-current", "string")),
        volume: as_f64(get_prop(app, "volume", "double")),
        muted: as_bool(get_prop(app, "mute", "flag")),
        speed: if speed > 0.0 { speed } else { 1.0 },
        sub_delay: as_f64(get_prop(app, "sub-delay", "double")),
        filename: as_string(get_prop(app, "filename", "string")),
        media_title: as_string(get_prop(app, "media-title", "string")),
        video_height: as_i64(get_prop(app, "video-params/h", "int64")),
        video_gamma: as_string(get_prop(app, "video-params/gamma", "string")),
        audio_codec: audio.map(|track| track.codec.clone()).unwrap_or_default(),
        audio_lang: audio.map(|track| track.lang.clone()).unwrap_or_default(),
        audio_channels: as_string(get_prop(app, "audio-params/channel-count", "string")),
        subtitle_lang: sub.map(|track| track.lang.clone()).unwrap_or_default(),
        ended: as_bool(get_prop(app, "eof-reached", "flag"))
            || (as_f64(get_prop(app, "duration", "double")) > 1.0
                && as_f64(get_prop(app, "time-pos", "double"))
                    >= as_f64(get_prop(app, "duration", "double")) - 0.4),
    };
    (tick, list)
}

fn tracks(app: &AppHandle) -> Vec<TrackInfo> {
    let count = as_i64(get_prop(app, "track-list/count", "int64")).max(0);
    let mut out = Vec::new();
    for index in 0..count {
        let prefix = format!("track-list/{index}");
        let kind = as_string(get_prop(app, &format!("{prefix}/type"), "string"));
        if kind != "audio" && kind != "sub" {
            continue;
        }
        let id = as_i64(get_prop(app, &format!("{prefix}/id"), "int64"));
        if id < 0 {
            continue;
        }
        out.push(TrackInfo {
            id,
            kind,
            codec: as_string(get_prop(app, &format!("{prefix}/codec"), "string")),
            lang: as_string(get_prop(app, &format!("{prefix}/lang"), "string")),
            title: as_string(get_prop(app, &format!("{prefix}/title"), "string")),
            selected: as_bool(get_prop(app, &format!("{prefix}/selected"), "flag")),
            channels: as_i64(get_prop(app, &format!("{prefix}/demux-channel-count"), "int64")),
            forced: as_bool(get_prop(app, &format!("{prefix}/forced"), "flag")),
            is_default: as_bool(get_prop(app, &format!("{prefix}/default"), "flag")),
        });
    }
    out
}

/// ¿Es una pista en español/castellano?
fn is_spanish(track: &TrackInfo) -> bool {
    let lang = track.lang.to_ascii_lowercase();
    lang == "spa" || lang == "es" || lang.starts_with("es-") || lang.starts_with("es_")
}

/// Prefiere Castellano sobre Latino dentro de las pistas en español.
fn prefers_castellano(track: &TrackInfo) -> bool {
    let lang = track.lang.to_ascii_lowercase();
    let text = format!("{} {}", track.title, track.lang).to_ascii_lowercase();
    if lang.starts_with("es-es") || lang.starts_with("es_es") {
        return true;
    }
    let has_castellano = text.contains("castellano") || text.contains("españa") || text.contains("spain");
    let has_latino = text.contains("latino") || text.contains("latam") || text.contains("mexic");
    has_castellano && !has_latino
}

/// Aplica la pista de audio por defecto (castellano si existe) y apaga subtítulos.
/// Devuelve `true` si ya dejó el archivo configurado.
fn apply_default_tracks(app: &AppHandle, list: &[TrackInfo]) -> bool {
    let audio: Vec<&TrackInfo> = list.iter().filter(|track| track.kind == "audio").collect();
    if audio.is_empty() {
        return false;
    }

    let spanish: Vec<&TrackInfo> = audio.iter().copied().filter(|track| is_spanish(track)).collect();
    let chosen = spanish
        .iter()
        .copied()
        .find(|track| prefers_castellano(track))
        .or_else(|| spanish.first().copied())
        .or_else(|| audio.iter().copied().find(|track| track.is_default))
        .unwrap_or(audio[0]);

    let applied = set_track(app, "audio", chosen.id).is_ok();
    // Siempre arrancar sin subtítulos.
    let _ = set_track(app, "sub", -1);
    applied
}

/// Hilo que publica `player://tick` y `player://tracks` cada 250 ms.
pub fn start_poller(app: AppHandle) {
    std::thread::Builder::new()
        .name("mpv-poller".into())
        .spawn(move || {
            let mut last_tracks = String::new();
            let mut last_file = String::new();
            let mut applied_for = String::new();
            loop {
                std::thread::sleep(Duration::from_millis(250));
                let (tick, list) = snapshot(&app);

                if tick.duration > 0.0 {
                    if let Some(title) = take_title() {
                        let _ = app.mpv().set_property("media-title", &json!(title), WINDOW);
                        continue;
                    }
                }

                if tick.filename != last_file {
                    last_file = tick.filename.clone();
                    applied_for.clear();
                }
                if !tick.filename.is_empty()
                    && applied_for != tick.filename
                    && apply_default_tracks(&app, &list)
                {
                    applied_for = tick.filename.clone();
                    // re-leer para reflejar la pista recién seleccionada
                    continue;
                }

                let _ = app.emit("player://tick", tick);
                if let Ok(stamp) = serde_json::to_string(&list) {
                    if stamp != last_tracks {
                        last_tracks = stamp;
                        let _ = app.emit("player://tracks", list);
                    }
                }
            }
        })
        .expect("no pude arrancar el poller de mpv");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_perfil_mapea_el_diseno_de_altavoces() {
        let profile = MpvHomeCinemaProfile::default();
        let config = build_mpv_config(&profile);
        assert_eq!(config.initial_options["audio-channels"], json!("auto-safe"));
        assert_eq!(config.initial_options["audio-spdif"], json!(""));
        assert_eq!(config.initial_options["audio-exclusive"], json!("no"));
        // Sin EQ (`standard`) no se instala cadena de filtros.
        assert!(!config.initial_options.contains_key("af"));

        let profile = MpvHomeCinemaProfile {
            speaker_layout: SpeakerLayout::Surround71,
            ..MpvHomeCinemaProfile::default()
        };
        assert_eq!(
            build_mpv_config(&profile).initial_options["audio-channels"],
            json!("7.1")
        );

        let profile = MpvHomeCinemaProfile {
            speaker_layout: SpeakerLayout::Passthrough,
            eq_preset: EqPreset::Cinema,
            ..MpvHomeCinemaProfile::default()
        };
        let config = build_mpv_config(&profile);
        assert_eq!(
            config.initial_options["audio-spdif"],
            json!("ac3,eac3,dts,dts-hd,truehd")
        );
        assert_eq!(config.initial_options["audio-exclusive"], json!("yes"));
        // Con bitstream decodifica el AVR: no se aplica EQ.
        assert!(!config.initial_options.contains_key("af"));
    }

    #[test]
    fn cada_preset_de_eq_tiene_sus_filtros() {
        assert_eq!(eq_filter_string("standard"), "");
        assert!(eq_filter_string("cinema").contains("equalizer=f=60"));
        assert!(eq_filter_string("voice").contains("acompressor="));
        assert!(eq_filter_string("music").contains("equalizer=f=12000"));
        assert_eq!(eq_filter_string("rock"), "");

        let profile = MpvHomeCinemaProfile {
            eq_preset: EqPreset::Cinema,
            ..MpvHomeCinemaProfile::default()
        };
        assert_eq!(
            build_mpv_config(&profile).initial_options["af"],
            json!(eq_filter_string("cinema"))
        );
    }

    #[test]
    fn el_perfil_fuerza_el_dispositivo_de_salida_solo_si_se_elige() {
        // Sin dispositivo elegido, mpv sigue al de Windows (no se toca audio-device).
        let profile = MpvHomeCinemaProfile::default();
        let config = build_mpv_config(&profile);
        assert!(!config.initial_options.contains_key("audio-device"));

        let profile = MpvHomeCinemaProfile {
            audio_device: "NVIDIA High Definition Audio".to_string(),
            ..MpvHomeCinemaProfile::default()
        };
        assert_eq!(
            build_mpv_config(&profile).initial_options["audio-device"],
            json!("NVIDIA High Definition Audio")
        );
    }

    #[test]
    fn el_modo_exclusivo_resuelve_segun_el_diseno() {
        // auto: exclusivo solo con passthrough.
        assert_eq!(
            AudioExclusive::Auto.resolve(SpeakerLayout::Passthrough),
            "yes"
        );
        assert_eq!(AudioExclusive::Auto.resolve(SpeakerLayout::Surround51), "no");
        // always / never son incondicionales.
        assert_eq!(AudioExclusive::Always.resolve(SpeakerLayout::Stereo), "yes");
        assert_eq!(
            AudioExclusive::Never.resolve(SpeakerLayout::Passthrough),
            "no"
        );

        for id in ["auto", "always", "never"] {
            assert_eq!(AudioExclusive::parse(id).unwrap().id(), id);
        }
        // Alias tolerados en la migración manual.
        assert_eq!(AudioExclusive::parse("yes"), Some(AudioExclusive::Always));
        assert_eq!(AudioExclusive::parse("shared"), Some(AudioExclusive::Never));
        assert!(AudioExclusive::parse("talvez").is_none());
    }

    #[test]
    fn los_ids_de_altavoz_y_eq_sobreviven_al_parseo() {
        for id in ["auto", "stereo", "5.1", "7.1", "passthrough"] {
            assert_eq!(SpeakerLayout::parse(id).unwrap().id(), id);
        }
        for id in ["standard", "cinema", "voice", "music"] {
            assert_eq!(EqPreset::parse(id).unwrap().id(), id);
        }
        assert!(SpeakerLayout::parse("atmos").is_none());
        assert!(EqPreset::parse("rock").is_none());
    }
}

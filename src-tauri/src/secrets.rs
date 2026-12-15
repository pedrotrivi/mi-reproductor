//! Secretos en el Administrador de credenciales de Windows.
//!
//! Cada PC guarda sus propias cuentas: el instalador no lleva ninguna clave y
//! nada de aquí viaja a otros equipos. El webview nunca recibe el valor en
//! claro, solo `secret_status` con la máscara.
//!
//! En builds de desarrollo, si el almacén de desarrollo no tiene nada, se
//! consulta el `.env` del proyecto. El instalable y el portable no leen ningún
//! `.env`: `env_config::load` llega vacío y el binario no incluye las claves.
//!
//! El modo desarrollo no lee ni escribe el almacén de la app instalada. Un
//! clon de GitHub abierto con `tauri dev` en el mismo PC empieza sin cuentas.

use keyring::{Entry, Error};

/// Almacén de la app instalada.
const RELEASE_SERVICE: &str = "com.trvideos.desktop";
/// Almacén aparte para `tauri dev` y los tests. No hereda las cuentas instaladas.
const DEV_SERVICE: &str = "com.trvideos.desktop.dev";
/// Servicio de la versión anterior al renombrado: sus secretos se heredan
/// solo en la app instalada, nunca en desarrollo.
const LEGACY_SERVICE: &str = "com.mireproductor.app";

fn service_name() -> &'static str {
    if cfg!(debug_assertions) {
        DEV_SERVICE
    } else {
        RELEASE_SERVICE
    }
}

pub const TMDB: &str = "tmdb";
pub const NEWZNAB: &str = "newznab";

/// Id del secreto con la `apikey` de un catálogo privado (Supabase).
pub fn catalog_apikey_id(profile_id: &str) -> String {
    format!("catalog:{}:apikey", profile_id.trim())
}

/// Id del secreto con el `Authorization: Bearer` de un catálogo privado.
pub fn catalog_token_id(profile_id: &str) -> String {
    format!("catalog:{}:token", profile_id.trim())
}

fn entry(id: &str) -> Result<Entry, String> {
    Entry::new(service_name(), id)
        .map_err(|err| format!("no pude abrir el almacén de credenciales: {err}"))
}

/// Lee un secreto guardado por este usuario de Windows, si existe.
pub fn get(id: &str) -> Option<String> {
    let entry = entry(id).ok()?;
    match entry.get_password() {
        Ok(value) => {
            let value = value.trim().to_string();
            (!value.is_empty()).then_some(value)
        }
        Err(Error::NoEntry) => inherit_legacy(id),
        Err(_) => None,
    }
}

/// Hereda el secreto del servicio antiguo (`mi-reproductor`) la primera vez,
/// para que el renombrado no obligue a reconectar las cuentas.
///
/// En desarrollo no se hereda nada: ni el almacén viejo ni el de la app
/// instalada. Si no, un clon abierto en este PC aparecería ya conectado.
fn inherit_legacy(id: &str) -> Option<String> {
    if cfg!(debug_assertions) {
        return None;
    }
    let old = Entry::new(LEGACY_SERVICE, id).ok()?;
    let value = old.get_password().ok()?.trim().to_string();
    if value.is_empty() {
        return None;
    }
    // Se copia al servicio nuevo; si falla, al menos esta sesión lo usa.
    let _ = set(id, &value);
    Some(value)
}

/// Guarda (o sustituye) el secreto. Un valor vacío equivale a borrarlo.
pub fn set(id: &str, value: &str) -> Result<(), String> {
    let value = value.trim();
    if value.is_empty() {
        return clear(id);
    }
    entry(id)?
        .set_password(value)
        .map_err(|err| format!("no pude guardar el secreto: {err}"))
}

pub fn clear(id: &str) -> Result<(), String> {
    match entry(id)?.delete_credential() {
        Ok(()) | Err(Error::NoEntry) => Ok(()),
        Err(err) => Err(format!("no pude borrar el secreto: {err}")),
    }
}

/// Últimos 4 caracteres, para que el usuario reconozca la clave sin verla.
pub fn masked(id: &str) -> Option<String> {
    let value = get(id)?;
    let chars: Vec<char> = value.chars().collect();
    let tail: String = chars[chars.len().saturating_sub(4)..].iter().collect();
    Some(format!("••••{tail}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Toca el Credential Manager real, pero con un id propio del test y limpieza.
    #[test]
    fn guarda_lee_enmascara_y_borra_un_secreto_de_prueba() {
        let id = format!("test-roundtrip-{}", std::process::id());
        set(&id, "  valor-de-prueba  ").expect("guardar en el Credential Manager");
        assert_eq!(get(&id).as_deref(), Some("valor-de-prueba"));
        assert_eq!(masked(&id).as_deref(), Some("••••ueba"));
        clear(&id).expect("borrar del Credential Manager");
        assert!(get(&id).is_none());
        // Borrar dos veces no debe fallar (NoEntry se trata como éxito).
        clear(&id).expect("borrar de nuevo");
    }

    #[test]
    fn un_valor_vacio_borra_el_secreto() {
        let id = format!("test-empty-{}", std::process::id());
        set(&id, "algo").expect("guardar");
        set(&id, "   ").expect("vaciar");
        assert!(get(&id).is_none());
    }

    #[test]
    fn el_desarrollo_no_comparte_almacen_con_la_app_instalada() {
        assert_ne!(DEV_SERVICE, RELEASE_SERVICE);
        assert_ne!(DEV_SERVICE, LEGACY_SERVICE);
        if cfg!(debug_assertions) {
            assert_eq!(service_name(), DEV_SERVICE);
        } else {
            assert_eq!(service_name(), RELEASE_SERVICE);
        }
    }

    #[test]
    fn los_secretos_de_catalogo_se_derivan_del_perfil() {
        assert_eq!(catalog_apikey_id("micatalogo"), "catalog:micatalogo:apikey");
        assert_eq!(catalog_token_id(" micatalogo "), "catalog:micatalogo:token");
        // Dos perfiles distintos no comparten secretos.
        assert_ne!(catalog_token_id("a"), catalog_token_id("b"));
    }
}

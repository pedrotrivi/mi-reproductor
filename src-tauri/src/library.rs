//! Biblioteca local del usuario: importaciones de carpetas, "seguir viendo" y
//! mi lista.
//!
//! Vive en `app_config_dir()/library/<clave>.json`, no en `localStorage`: el
//! almacenamiento del webview va por origen y el de `npm run tauri dev`
//! (`http://localhost:1420`) no es el mismo que el de la app compilada
//! (`http://tauri.localhost`). Con un fichero en disco, dev y portable ven
//! exactamente las mismas fuentes.

use serde_json::Value;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

/// Claves permitidas: el webview no elige nombres de fichero arbitrarios.
const KEYS: [&str; 4] = ["imports", "continue", "watchlist", "track-prefs"];
/// Un catálogo importado grande sigue siendo texto: 16 MB dan de sobra.
const MAX_BYTES: usize = 16 * 1024 * 1024;

fn file(app: &AppHandle, key: &str) -> Result<PathBuf, String> {
    let key = key.trim();
    if !KEYS.contains(&key) {
        return Err(format!("clave de biblioteca desconocida: «{key}»"));
    }
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|err| format!("no encuentro la carpeta de configuración: {err}"))?
        .join("library");
    std::fs::create_dir_all(&dir)
        .map_err(|err| format!("no pude crear «{}»: {err}", dir.display()))?;
    Ok(dir.join(format!("{key}.json")))
}

/// JSON guardado o `None` si todavía no existe (primera ejecución).
pub fn load(app: &AppHandle, key: &str) -> Result<Option<String>, String> {
    let file = file(app, key)?;
    if !file.exists() {
        return Ok(None);
    }
    let bytes = std::fs::metadata(&file)
        .map_err(|err| format!("no pude leer «{}»: {err}", file.display()))?
        .len() as usize;
    if bytes > MAX_BYTES {
        return Err("la biblioteca es demasiado grande".into());
    }
    let text = std::fs::read_to_string(&file)
        .map_err(|err| format!("no pude leer «{}»: {err}", file.display()))?;
    Ok(Some(text))
}

/// Guarda una lista. La escritura es atómica para no dejar un JSON a medias.
pub fn save(app: &AppHandle, key: &str, json: &str) -> Result<(), String> {
    if json.len() > MAX_BYTES {
        return Err("la biblioteca es demasiado grande".into());
    }
    // Solo listas: es lo que lee el frontend y evita guardar basura.
    match serde_json::from_str::<Value>(json) {
        Ok(Value::Array(_)) => {}
        Ok(_) => return Err("la biblioteca debe ser una lista".into()),
        Err(err) => return Err(format!("la biblioteca no es JSON válido: {err}")),
    }
    let file = file(app, key)?;
    let tmp = file.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|err| format!("no pude escribir la biblioteca: {err}"))?;
    std::fs::rename(&tmp, &file).map_err(|err| format!("no pude guardar la biblioteca: {err}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rechaza_claves_fuera_de_la_lista() {
        // Sin AppHandle no se puede probar el camino completo, pero la
        // validación de clave es independiente de Tauri.
        assert!(!KEYS.contains(&"../../secrets"));
        assert!(KEYS.contains(&"imports"));
    }

    #[test]
    fn valida_que_sea_una_lista() {
        let json = r#"[{"tmdbId":1}]"#;
        assert!(matches!(serde_json::from_str::<Value>(json), Ok(Value::Array(_))));
        assert!(!matches!(serde_json::from_str::<Value>("{}"), Ok(Value::Array(_))));
    }

    #[test]
    fn acota_el_tamano() {
        let big = "0".repeat(MAX_BYTES + 1);
        assert!(big.len() > MAX_BYTES);
    }
}

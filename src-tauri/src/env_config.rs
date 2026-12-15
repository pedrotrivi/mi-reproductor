//! Lectura del `.env` del proyecto sin dependencias externas.
//!
//! Solo en desarrollo. Busca el primer `.env` en: la variable
//! `MI_REPRODUCTOR_ENV`, el directorio actual si está dentro del proyecto, la
//! raíz del proyecto y los ancestros del ejecutable que sigan dentro del
//! proyecto. No sube a carpetas padre.
//!
//! El instalable y el portable no ejecutan esta búsqueda: `load` devuelve vacío
//! y ninguna clave entra en el .exe.
//! No modifica el entorno del proceso: las variables quedan en esta estructura,
//! así que nada se filtra a procesos hijos (ffmpeg, mpv) ni a otras librerías.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub struct EnvFile {
    vars: HashMap<String, String>,
    /// Ruta del `.env` encontrado (diagnóstico en desarrollo).
    #[allow(dead_code)]
    pub path: Option<PathBuf>,
}

impl EnvFile {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.vars.get(key).map(String::as_str).filter(|value| !value.is_empty())
    }
}

pub fn load() -> EnvFile {
    // Instalador y portable se compilan sin `debug_assertions`. No abren ningún
    // `.env`, ni aunque exista `MI_REPRODUCTOR_ENV` o un fichero junto al .exe:
    // las claves no forman parte del binario. Cada PC las guarda después, en
    // el Administrador de credenciales de su usuario.
    load_with(cfg!(debug_assertions))
}

fn load_with(read_env_file: bool) -> EnvFile {
    if !read_env_file {
        return EnvFile {
            vars: HashMap::new(),
            path: None,
        };
    }
    for path in candidates() {
        if let Ok(text) = std::fs::read_to_string(&path) {
            return EnvFile {
                vars: parse(&text),
                path: Some(path),
            };
        }
    }
    EnvFile {
        vars: HashMap::new(),
        path: None,
    }
}

fn project_root() -> &'static Path {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest.parent().unwrap_or(manifest)
}

fn candidates() -> Vec<PathBuf> {
    let root = project_root();
    let mut out = Vec::new();
    if let Ok(explicit) = std::env::var("MI_REPRODUCTOR_ENV") {
        out.push(PathBuf::from(explicit));
    }
    if let Ok(cwd) = std::env::current_dir() {
        push_within(&mut out, &cwd, root);
    }
    push_within(&mut out, root, root);
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            push_within(&mut out, dir, root);
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|path| seen.insert(path.clone()));
    out
}

/// Añade `<dir>/.env` desde `start` hacia arriba, y se detiene en `root`.
fn push_within(out: &mut Vec<PathBuf>, start: &Path, root: &Path) {
    let mut dir = Some(start);
    while let Some(current) = dir {
        if !current.starts_with(root) {
            break;
        }
        out.push(current.join(".env"));
        if current == root {
            break;
        }
        dir = current.parent();
    }
}

fn parse(text: &str) -> HashMap<String, String> {
    let mut vars = HashMap::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line).trim_start();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        vars.insert(key.to_string(), unquote(value.trim()).to_string());
    }
    vars
}

fn unquote(value: &str) -> &str {
    for quote in ['"', '\''] {
        if value.len() >= 2 && value.starts_with(quote) && value.ends_with(quote) {
            return &value[1..value.len() - 1];
        }
    }
    // Comentario al final de una línea sin comillas: KEY=valor  # nota
    match value.find(" #") {
        Some(index) => value[..index].trim_end(),
        None => value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignora_comentarios_y_lineas_sin_igual() {
        let vars = parse(
            "#ALLDEBRID\nUsuario: ejemplo\nALLDEBRID_API_KEY=abc123\n\nALLDEBRID_TOKEN=\"xyz\"\n",
        );
        assert_eq!(vars.get("ALLDEBRID_API_KEY").map(String::as_str), Some("abc123"));
        assert_eq!(vars.get("ALLDEBRID_TOKEN").map(String::as_str), Some("xyz"));
        assert!(!vars.contains_key("Usuario"));
        assert_eq!(vars.len(), 2);
    }

    #[test]
    fn admite_export_comillas_y_comentario_final() {
        let vars = parse(
            "export ALLDEBRID_API_KEY='con espacios'\nOTRA=valor  # nota\nexport MALA=\"sin cerrar\n",
        );
        assert_eq!(
            vars.get("ALLDEBRID_API_KEY").map(String::as_str),
            Some("con espacios")
        );
        assert_eq!(vars.get("OTRA").map(String::as_str), Some("valor"));
    }

    #[test]
    fn el_instalable_no_lee_ningun_env() {
        let env = load_with(false);
        assert!(env.path.is_none());
        assert!(env.get("ALLDEBRID_API_KEY").is_none());
        assert!(env.get("TORBOX_API_KEY").is_none());
        assert!(env.get("TMDB_API_KEY").is_none());
        assert!(env.get("VITE_TMDB_API_KEY").is_none());
        assert!(env.vars.is_empty());
    }

    #[test]
    fn no_lee_un_env_fuera_del_proyecto() {
        let root = Path::new(r"C:\nebula\mi-reproductor");
        let mut out = Vec::new();
        push_within(&mut out, Path::new(r"C:\nebula"), root);
        assert!(out.is_empty());
        push_within(&mut out, root.join("src-tauri").as_path(), root);
        assert_eq!(
            out,
            vec![
                root.join("src-tauri").join(".env"),
                root.join(".env"),
            ]
        );
    }

    #[test]
    fn encuentra_el_env_del_proyecto_si_existe() {
        let env = load();
        if let Some(path) = &env.path {
            assert!(path.file_name().map(|name| name == ".env").unwrap_or(false));
        }
    }
}

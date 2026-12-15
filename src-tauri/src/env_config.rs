//! Lectura del `.env` del proyecto sin dependencias externas.
//!
//! Busca el primer `.env` en: la variable `MI_REPRODUCTOR_ENV`, el directorio
//! actual y sus padres, el padre del `Cargo.toml` y los ancestros del ejecutable.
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
    // En la build que se distribuye no leemos ningún `.env`: cada PC guarda sus
    // cuentas con su usuario de Windows (Ajustes → Servicios). El `.env` queda
    // como atajo de desarrollo, salvo que se indique una ruta explícita.
    if !cfg!(debug_assertions) && std::env::var("MI_REPRODUCTOR_ENV").is_err() {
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

fn candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(explicit) = std::env::var("MI_REPRODUCTOR_ENV") {
        out.push(PathBuf::from(explicit));
    }
    if let Ok(cwd) = std::env::current_dir() {
        push_ancestors(&mut out, &cwd);
    }
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    push_ancestors(&mut out, manifest.parent().unwrap_or(manifest));
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            push_ancestors(&mut out, dir);
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|path| seen.insert(path.clone()));
    out
}

fn push_ancestors(out: &mut Vec<PathBuf>, start: &Path) {
    let mut dir = Some(start);
    while let Some(current) = dir {
        out.push(current.join(".env"));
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
    fn encuentra_el_env_del_proyecto_si_existe() {
        let env = load();
        if let Some(path) = &env.path {
            assert!(path.file_name().map(|name| name == ".env").unwrap_or(false));
        }
    }
}

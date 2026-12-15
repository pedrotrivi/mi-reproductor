use serde::Deserialize;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};
use tokio::process::Command;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefreshResult {
    pub ok: bool,
    pub message: Option<String>,
    pub error: Option<String>,
    pub updated: Option<bool>,
    pub movies: Option<u32>,
    pub series: Option<u32>,
    pub links: Option<u32>,
}

pub fn sync_script_dir(app: &AppHandle) -> Result<PathBuf, String> {
    if let Ok(resource) = app.path().resource_dir() {
        let bundled = resource.join("nebula-sync");
        if bundled.join("sync_cli.py").is_file() {
            return Ok(bundled);
        }
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let dev = manifest.join("../nebula-sync");
    if dev.join("sync_cli.py").is_file() {
        return Ok(dev.canonicalize().unwrap_or(dev));
    }
    Err("no encuentro nebula-sync/sync_cli.py (¿falta en el bundle?)".into())
}

pub fn catalog_db_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|err| format!("app_data_dir: {err}"))?;
    Ok(dir.join("nebula").join("catalog.sqlite"))
}

async fn python_exe() -> Result<Vec<String>, String> {
    let candidates: &[&[&str]] = &[&["py", "-3"], &["python"], &["python3"]];
    for parts in candidates {
        let mut cmd = Command::new(parts[0]);
        for arg in &parts[1..] {
            cmd.arg(*arg);
        }
        let ok = cmd
            .args(["-c", "import requests, sqlite3"])
            .status()
            .await
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            return Ok(parts.iter().map(|s| (*s).to_string()).collect());
        }
    }
    Err(
        "necesitas Python 3 con «requests» (pip install requests) para sincronizar el catálogo Nebula"
            .into(),
    )
}

async fn run_sync_cli(
    app: &AppHandle,
    sync_json: &Path,
    db_path: &Path,
    export_only: bool,
) -> Result<RefreshResult, String> {
    let script_dir = sync_script_dir(app)?;
    let script = script_dir.join("sync_cli.py");
    let python = python_exe().await?;
    let mut cmd = Command::new(&python[0]);
    for arg in python.iter().skip(1) {
        cmd.arg(arg);
    }

    cmd.arg(&script)
        .arg(sync_json)
        .arg(db_path)
        .current_dir(&script_dir)
        .env("PYTHONUTF8", "1");

    if export_only {
        cmd.arg("--export-only");
    }

    let output = cmd
        .output()
        .await
        .map_err(|err| format!("no pude ejecutar sync_cli.py: {err}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if stdout.is_empty() {
        return Err(if stderr.is_empty() {
            format!(
                "sync_cli terminó con código {} sin salida",
                output.status.code().unwrap_or(-1)
            )
        } else {
            stderr
        });
    }

    serde_json::from_str::<RefreshResult>(&stdout).map_err(|err| {
        format!(
            "salida inválida de sync_cli: {err}\n{stdout}\n{stderr}"
        )
    })
}

pub async fn refresh_catalog(
    app: &AppHandle,
    sync_json_path: &str,
    export_only: bool,
) -> Result<RefreshResult, String> {
    let sync_json = PathBuf::from(sync_json_path.trim());
    if !sync_json.is_file() {
        return Err(format!("no existe {}", sync_json.display()));
    }
    let db_path = catalog_db_path(app)?;
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("no pude crear {}: {err}", parent.display()))?;
    }
    let result = run_sync_cli(app, &sync_json, &db_path, export_only).await?;
    if !result.ok {
        return Err(result.error.unwrap_or_else(|| "sincronización fallida".into()));
    }
    Ok(result)
}

pub async fn title_sources(app: &AppHandle, sync_json_path: &str, tmdb_id: i64) -> Result<String, String> {
    let sync_json = PathBuf::from(sync_json_path.trim());
    let db_path = catalog_db_path(app)?;
    if !db_path.is_file() {
        return Err("aún no hay catálogo Nebula en este equipo: pulsa Sincronizar Nebula".into());
    }
    let script_dir = sync_script_dir(app)?;
    let script = script_dir.join("sync_cli.py");
    let python = python_exe().await?;
    let mut cmd = Command::new(&python[0]);
    for arg in python.iter().skip(1) {
        cmd.arg(arg);
    }
    let output = cmd
        .arg(&script)
        .arg(if sync_json.is_file() { sync_json } else { script_dir.join("sync.json.example") })
        .arg(&db_path)
        .arg("--tmdb")
        .arg(tmdb_id.to_string())
        .current_dir(&script_dir)
        .env("PYTHONUTF8", "1")
        .output()
        .await
        .map_err(|err| format!("no pude leer el catálogo Nebula: {err}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if stdout.is_empty() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "consulta Nebula sin salida".into()
        } else {
            stderr
        });
    }
    let value: serde_json::Value = serde_json::from_str(&stdout)
        .map_err(|err| format!("respuesta inválida del catálogo Nebula: {err}"))?;
    if value.get("ok").and_then(|v| v.as_bool()) != Some(true) {
        return Err(value
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("no pude leer las fuentes Nebula")
            .to_string());
    }
    let catalog = value.get("catalog").cloned().unwrap_or(serde_json::json!({"entries": []}));
    serde_json::to_string(&catalog).map_err(|err| format!("no pude serializar las fuentes: {err}"))
}
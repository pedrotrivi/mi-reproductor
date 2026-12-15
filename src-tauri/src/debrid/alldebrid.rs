//! AllDebrid API v4.1.
//!
//! Flujo: `magnet/upload` -> `magnet/status` (sondeo) -> elegir el vídeo
//! principal -> `link/unlock`. El enlace final es un HTTPS con soporte Range,
//! así que después entra en `stream_proxy` como cualquier otra URL remota.

use super::{
    base_name, client, display_name, iso_from_unix, percent, pick_main, Account, Candidate,
    ResolvedStream, UnlockError, UnlockedLink,
};
use crate::release;
use serde_json::Value;
use std::fmt;
use std::time::Duration;

const AGENT: &str = "TRVideos";
const API: &str = "https://api.alldebrid.com/v4.1";
const POLL: Duration = Duration::from_secs(5);
const MAX_POLLS: usize = 60;
/// Hoster que prepara el enlace en servidor (Mega, 1fichier grandes…).
const DELAYED_POLL: Duration = Duration::from_secs(3);
const MAX_DELAYED_POLLS: usize = 15;

pub struct ApiError {
    pub code: String,
    pub message: String,
}

impl ApiError {
    /// Errores que se resuelven esperando: el magnet aún se está preparando.
    fn transient(&self) -> bool {
        self.code == "MAGNET_IN_QUEUE" || self.code.starts_with("MAGNET_PROCESSING")
    }

    /// AllDebrid todavía está preparando un enlace de hoster (flujo delayed).
    fn delayed_pending(&self) -> bool {
        self.code == "LINK_PROCESSING"
            || self.code == "DELAYED_PROCESSING"
            || self.code == "DELAYED_SERVER_ERROR"
            || self.code == "DELAYED_LINK_ERROR"
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "AllDebrid {}: {}", self.code, self.message)
    }
}

pub struct Client {
    client: reqwest::Client,
    api_key: String,
}

impl Client {
    pub fn new(api_key: impl Into<String>) -> Result<Self, String> {
        let api_key = api_key.into().trim().to_string();
        if api_key.is_empty() {
            return Err("falta la API key de AllDebrid".into());
        }
        Ok(Self { client: client(30)?, api_key })
    }

    pub async fn resolve(
        &self,
        magnet: &str,
        notify: &mut (dyn FnMut(&str) + Send),
    ) -> Result<ResolvedStream, String> {
        let id = self.upload(magnet).await?;
        notify(&format!("Magnet {id} aceptado; AllDebrid lo está preparando…"));

        let files = self.wait_ready(id, notify).await?;
        let pick = pick_main(&files, None, None)
            .ok_or_else(|| "el magnet no contiene ningún archivo reproducible".to_string())?;

        notify(&format!("Desbloqueando {}…", display_name(pick)));
        let url = self.unlock(&pick.link).await?;
        Ok(ResolvedStream {
            url,
            filename: display_name(pick).to_string(),
            size: pick.size,
        })
    }

    /// Cuenta del usuario, para la tarjeta de Ajustes → Servicios.
    pub async fn account(&self) -> Result<Account, String> {
        let value = self.get("user", &[]).await.map_err(|err| err.to_string())?;
        let user = &value["data"]["user"];
        let username = user["username"].as_str().unwrap_or("").to_string();
        if username.is_empty() {
            return Err("AllDebrid no devolvió los datos de la cuenta".into());
        }
        let premium = user["isPremium"].as_bool().unwrap_or(false);
        Ok(Account {
            username,
            email: user["email"].as_str().unwrap_or("").to_string(),
            plan: if premium { "Premium".into() } else { "Gratis".into() },
            premium,
            expires_at: user["premiumUntil"].as_i64().filter(|ts| *ts > 0).map(iso_from_unix),
        })
    }

    /// Sube el magnet y lo deja en la cuenta, sin esperar a que esté listo.
    pub async fn enqueue(&self, magnet: &str) -> Result<i64, String> {
        self.upload(magnet).await
    }

    async fn upload(&self, magnet: &str) -> Result<i64, String> {
        let value = self
            .get("magnet/upload", &[("magnets[]", magnet)])
            .await
            .map_err(|err| err.to_string())?;
        let first = value["data"]["magnets"]
            .as_array()
            .and_then(|magnets| magnets.first())
            .ok_or_else(|| "AllDebrid no devolvió el magnet subido".to_string())?;
        if first.get("error").is_some() {
            let message = first["error"]["message"].as_str().unwrap_or("magnet rechazado");
            return Err(format!("magnet rechazado: {message}"));
        }
        first["id"]
            .as_i64()
            .ok_or_else(|| "AllDebrid no devolvió el id del magnet".to_string())
    }

    async fn wait_ready(
        &self,
        id: i64,
        notify: &mut (dyn FnMut(&str) + Send),
    ) -> Result<Vec<Candidate>, String> {
        let id_text = id.to_string();
        for attempt in 0..MAX_POLLS {
            match self.get("magnet/status", &[("id", id_text.as_str())]).await {
                Ok(value) => {
                    let Some(entry) = magnet_entry(&value) else {
                        return Err("AllDebrid no devolvió el estado del magnet".into());
                    };
                    let state = entry["status"].as_str().unwrap_or("");
                    if state.eq_ignore_ascii_case("ready") {
                        let files = collect_files(entry);
                        if files.is_empty() {
                            return Err("el magnet está listo pero no expone archivos".into());
                        }
                        return Ok(files);
                    }
                    notify(&format!(
                        "AllDebrid: {} ({}/{MAX_POLLS}){}",
                        if state.is_empty() { "preparando" } else { state },
                        attempt + 1,
                        progress_hint(entry)
                    ));
                }
                Err(err) if err.transient() => {
                    notify(&format!("AllDebrid sigue preparando ({}/{MAX_POLLS})", attempt + 1));
                }
                Err(err) => return Err(err.to_string()),
            }
            tokio::time::sleep(POLL).await;
        }
        Err("el magnet sigue descargándose en AllDebrid; reinténtalo en unos minutos".into())
    }

    async fn unlock(&self, link: &str) -> Result<String, String> {
        let value = self
            .get("link/unlock", &[("link", link)])
            .await
            .map_err(|err| err.to_string())?;
        value["data"]["link"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| "AllDebrid no devolvió el enlace final".to_string())
    }

    /// Desbloquea un enlace de hoster (`link/unlock`) y sigue el flujo delayed
    /// si AllDebrid necesita prepararlo antes de entregar la URL final.
    pub async fn unlock_hoster(&self, link: &str) -> Result<UnlockedLink, UnlockError> {
        let link = link.trim();
        if !(link.starts_with("http://") || link.starts_with("https://")) {
            return Err(UnlockError::new("LINK_INVALID", "el enlace no es http(s)"));
        }

        let mut value = self
            .post("link/unlock", &[("link", link)])
            .await
            .map_err(UnlockError::from)?;
        if let Some(id) = delayed_id(&value) {
            value = self.wait_delayed(&id).await?;
        }

        let data = &value["data"];
        let url = data["link"]
            .as_str()
            .filter(|url| url.starts_with("http"))
            .map(str::to_string)
            .ok_or_else(|| UnlockError::new("LINK_EMPTY", "AllDebrid no devolvió un enlace directo"))?;

        // El nombre del archivo puede quedarse corto ("predator.4k-kc.mkv");
        // las carpetas del magnet suelen llevar la calidad y el audio.
        let mut names: Vec<String> = Vec::new();
        if let Some(name) = data["filename"].as_str() {
            names.push(name.to_string());
        }
        collect_path_names(&data["path"], &mut names);
        if names.is_empty() {
            let path = url.split(['?', '#']).next().unwrap_or(&url);
            names.push(base_name(path));
        }
        let filename = release::richest_name(names);

        let mut size = data["filesize"].as_u64().unwrap_or(0);
        if size == 0 {
            size = path_size(&data["path"], &filename);
        }

        Ok(UnlockedLink {
            url,
            filename,
            size,
            host: data["host"].as_str().unwrap_or("").to_string(),
            streams: collect_streams(data),
        })
    }

    /// Sondea `link/delayed` hasta que el enlace esté listo.
    async fn wait_delayed(&self, id: &str) -> Result<Value, UnlockError> {
        for _ in 0..MAX_DELAYED_POLLS {
            match self.post("link/delayed", &[("id", id)]).await {
                Ok(value) => return Ok(value),
                Err(err) if err.delayed_pending() => tokio::time::sleep(DELAYED_POLL).await,
                Err(err) => return Err(err.into()),
            }
        }
        Err(UnlockError::new(
            "LINK_DELAYED_TIMEOUT",
            "el hoster sigue preparando el archivo; reinténtalo en unos segundos",
        ))
    }

    async fn post(&self, path: &str, params: &[(&str, &str)]) -> Result<Value, ApiError> {
        let mut form: Vec<(&str, &str)> = vec![("agent", AGENT), ("apikey", self.api_key.as_str())];
        form.extend_from_slice(params);
        let response = self
            .client
            .post(format!("{API}/{path}"))
            .form(&form)
            .send()
            .await
            .map_err(|err| ApiError {
                code: "NETWORK".into(),
                message: err.to_string(),
            })?;
        decode(response).await
    }

    /// Resuelve el magnet solo si AllDebrid ya lo tiene (`instant` y estado Ready).
    ///
    /// Un magnet que no pasa a Ready se borra: `magnet/upload` no debe dejar
    /// una descarga nueva en la cuenta.
    pub async fn resolve_if_ready(
        &self,
        magnet: &str,
        notify: &mut (dyn FnMut(&str) + Send),
        season: Option<u32>,
        episode: Option<u32>,
    ) -> Result<ResolvedStream, String> {
        let hash = hash_of_magnet(magnet).ok_or_else(|| "el magnet no lleva un hash btih".to_string())?;
        let cached = self.cached_hashes(&[hash.clone()]).await?;
        if !cached.iter().any(|item| item.eq_ignore_ascii_case(&hash)) {
            return Err("el torrent no está en caché en AllDebrid".into());
        }
        let id = self.upload(magnet).await?;
        notify(&format!("Magnet {id} aceptado; comprobando si AllDebrid lo tiene listo…"));
        match self.ready_files(id).await {
            Ok(files) => {
                let pick = pick_main(&files, season, episode)
                    .ok_or_else(|| "el magnet no contiene ningún archivo reproducible".to_string())?;
                notify(&format!("Desbloqueando {}…", display_name(pick)));
                let url = self.unlock(&pick.link).await?;
                Ok(ResolvedStream {
                    url,
                    filename: display_name(pick).to_string(),
                    size: pick.size,
                })
            }
            Err(err) => {
                self.delete_magnet(id).await;
                Err(err)
            }
        }
    }

    /// Magnets de la cuenta que ya están en Ready.
    pub async fn cloud_items(&self) -> Result<Vec<super::CloudItem>, String> {
        let value = self.get("magnet/status", &[]).await.map_err(|err| err.to_string())?;
        Ok(cloud_of(&value))
    }

    /// Descargas unificadas de AllDebrid (magnets) con progreso y archivos.
    pub async fn list_downloads(&self) -> Result<Vec<super::DownloadItem>, String> {
        let value = self.get("magnet/status", &[]).await.map_err(|err| err.to_string())?;
        Ok(magnet_list(&value).iter().map(|entry| download_of(entry)).collect())
    }

    /// Desbloquea el enlace interno (`l`) de un archivo del magnet.
    pub async fn resolve_download(&self, file_link: &str) -> Result<String, String> {
        self.unlock(file_link).await
    }

    /// Borra el magnet de la cuenta de AllDebrid.
    pub async fn delete_download(&self, id: &str) -> Result<(), String> {
        self.get("magnet/delete", &[("id", id)])
            .await
            .map_err(|err| err.to_string())?;
        Ok(())
    }

    /// Unos pocos sondeos cortos: un magnet instantáneo pasa a Ready enseguida.
    async fn ready_files(&self, id: i64) -> Result<Vec<Candidate>, String> {
        let id_text = id.to_string();
        for attempt in 0..3 {
            match self.get("magnet/status", &[("id", id_text.as_str())]).await {
                Ok(value) => {
                    let Some(entry) = magnet_entry(&value) else {
                        return Err("AllDebrid no devolvió el estado del magnet".into());
                    };
                    let state = entry["status"].as_str().unwrap_or("");
                    if state.eq_ignore_ascii_case("ready") {
                        let files = collect_files(entry);
                        if files.is_empty() {
                            return Err("el magnet está listo pero no expone archivos".into());
                        }
                        return Ok(files);
                    }
                    if attempt == 2 {
                        return Err("AllDebrid aceptó el magnet pero no está en caché".into());
                    }
                }
                Err(err) if err.transient() && attempt < 2 => {}
                Err(err) => return Err(err.to_string()),
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        Err("AllDebrid aceptó el magnet pero no está en caché".into())
    }

    async fn delete_magnet(&self, id: i64) {
        let id_text = id.to_string();
        let _ = self.get("magnet/delete", &[("id", id_text.as_str())]).await;
    }

    /// Hashes con disponibilidad instantánea. Un lote fallido no descarta el resto.
    pub async fn cached_hashes(&self, hashes: &[String]) -> Result<Vec<String>, String> {
        let mut cached = Vec::new();
        for chunk in hashes.chunks(25) {
            let params: Vec<(&str, &str)> = chunk.iter().map(|hash| ("magnets[]", hash.as_str())).collect();
            let value = self.get("magnet/instant", &params).await.map_err(|err| err.to_string())?;
            collect_instant(&value["data"]["magnets"], &mut cached);
        }
        Ok(cached)
    }

    async fn get(&self, path: &str, params: &[(&str, &str)]) -> Result<Value, ApiError> {
        let mut query: Vec<(&str, &str)> = vec![("agent", AGENT), ("apikey", self.api_key.as_str())];
        query.extend_from_slice(params);

        let response = self
            .client
            .get(format!("{API}/{path}"))
            .query(&query)
            .send()
            .await
            .map_err(|err| ApiError {
                code: "NETWORK".into(),
                message: err.to_string(),
            })?;

        decode(response).await
    }
}

async fn decode(response: reqwest::Response) -> Result<Value, ApiError> {
    let body = response.text().await.map_err(|err| ApiError {
        code: "NETWORK".into(),
        message: err.to_string(),
    })?;
    if body.trim().is_empty() {
        return Err(ApiError {
            code: "EMPTY_RESPONSE".into(),
            message: "AllDebrid devolvió una respuesta vacía".into(),
        });
    }
    let value: Value = serde_json::from_str(&body).map_err(|err| ApiError {
        code: "BAD_JSON".into(),
        message: format!("respuesta ilegible: {err}"),
    })?;

    if value["status"].as_str() == Some("success") {
        Ok(value)
    } else {
        Err(ApiError {
            code: value["error"]["code"].as_str().unwrap_or("UNKNOWN").to_string(),
            message: value["error"]["message"]
                .as_str()
                .unwrap_or("error de AllDebrid")
                .to_string(),
        })
    }
}

/// Marca como cacheados los imanes con `instant: true` (array u objeto).
fn collect_instant(node: &Value, out: &mut Vec<String>) {
    match node {
        Value::Array(items) => {
            for item in items {
                collect_instant(item, out);
            }
        }
        Value::Object(map) => {
            let instant = map.get("instant").and_then(Value::as_bool) == Some(true);
            if instant {
                let hash = map
                    .get("hash")
                    .and_then(Value::as_str)
                    .or_else(|| map.get("magnet").and_then(Value::as_str))
                    .unwrap_or("");
                let hash = hash.trim().to_ascii_lowercase();
                if hash.len() == 40 && hash.chars().all(|ch| ch.is_ascii_hexdigit()) {
                    out.push(hash);
                }
            }
            for (key, child) in map {
                let key = key.trim().to_ascii_lowercase();
                if key.len() == 40
                    && key.chars().all(|ch| ch.is_ascii_hexdigit())
                    && (child.get("instant").and_then(Value::as_bool) == Some(true) || child.as_bool() == Some(true))
                {
                    out.push(key);
                }
            }
        }
        _ => {}
    }
}

/// Id del flujo delayed, que AllDebrid devuelve como número o texto.
fn delayed_id(value: &Value) -> Option<String> {
    match &value["data"]["delayed"] {
        Value::Number(number) => Some(number.to_string()),
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        _ => None,
    }
}

/// Nombres de carpetas y archivos del `path` del unlock.
fn collect_path_names(node: &Value, out: &mut Vec<String>) {
    match node {
        Value::Array(items) => {
            for item in items {
                collect_path_names(item, out);
            }
        }
        Value::Object(map) => {
            if let Some(name) = map.get("n").and_then(Value::as_str) {
                out.push(name.to_string());
            }
            if let Some(children) = map.get("e") {
                collect_path_names(children, out);
            }
        }
        _ => {}
    }
}

/// Tamaño del archivo elegido, buscándolo en el `path` cuando falta `filesize`.
fn path_size(node: &Value, filename: &str) -> u64 {
    match node {
        Value::Array(items) => items.iter().map(|item| path_size(item, filename)).find(|size| *size > 0).unwrap_or(0),
        Value::Object(map) => {
            if map.get("n").and_then(Value::as_str) == Some(filename) {
                return map.get("s").and_then(Value::as_u64).unwrap_or(0);
            }
            map.get("e")
                .map(|children| path_size(children, filename))
                .unwrap_or(0)
        }
        _ => 0,
    }
}

fn collect_streams(data: &Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(items) = data["streams"].as_array() {
        for item in items {
            if let Some(link) = item["link"].as_str().or_else(|| item.as_str()) {
                out.push(link.to_string());
            }
        }
    }
    if let Some(items) = data["streaming"].as_array() {
        for item in items {
            if let Some(link) = item.as_str() {
                out.push(link.to_string());
            }
        }
    }
    out
}

fn hash_of_magnet(magnet: &str) -> Option<String> {
    let lower = magnet.to_ascii_lowercase();
    let start = lower.find("btih:")? + 5;
    let hash: String = magnet[start..]
        .chars()
        .take_while(|ch| ch.is_ascii_alphanumeric())
        .collect();
    let hash = hash.to_ascii_lowercase();
    (hash.len() == 40 && hash.chars().all(|ch| ch.is_ascii_hexdigit())).then_some(hash)
}

fn magnet_ready(entry: &Value) -> bool {
    entry["status"].as_str().unwrap_or("").eq_ignore_ascii_case("ready")
        || entry["statusCode"].as_i64() == Some(4)
}

fn entry_hash(entry: &Value) -> Option<String> {
    if let Some(hash) = entry["hash"].as_str() {
        let hash = hash.trim().to_ascii_lowercase();
        if hash.len() == 40 && hash.chars().all(|ch| ch.is_ascii_hexdigit()) {
            return Some(hash);
        }
    }
    entry["magnet"].as_str().and_then(hash_of_magnet)
}

fn entry_files(entry: &Value) -> Vec<String> {
    let mut names = Vec::new();
    if let Some(items) = entry["files"].as_array() {
        for item in items {
            if let Some(name) = item["n"].as_str().or_else(|| item["filename"].as_str()) {
                let name = name.trim();
                if !name.is_empty() {
                    names.push(name.to_string());
                }
            }
        }
    }
    names
}

fn entry_size(entry: &Value) -> u64 {
    entry["size"]
        .as_u64()
        .or_else(|| entry["size"].as_i64().filter(|size| *size > 0).map(|size| size as u64))
        .unwrap_or(0)
}

fn magnet_list(value: &Value) -> Vec<&Value> {
    match &value["data"]["magnets"] {
        Value::Array(items) => items.iter().collect(),
        Value::Object(_) => vec![&value["data"]["magnets"]],
        _ => Vec::new(),
    }
}

/// Magnets Ready de `magnet/status` (lista completa u objeto suelto).
fn cloud_of(value: &Value) -> Vec<super::CloudItem> {
    let mut items = Vec::new();
    for entry in magnet_list(value) {
        if !magnet_ready(entry) {
            continue;
        }
        let Some(hash) = entry_hash(entry) else { continue };
        if items.iter().any(|item: &super::CloudItem| item.hash == hash) {
            continue;
        }
        let name = entry["filename"]
            .as_str()
            .or_else(|| entry["name"].as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        items.push(super::CloudItem {
            hash,
            name,
            size: entry_size(entry),
            files: entry_files(entry),
            provider: super::Provider::AllDebrid,
        });
    }
    items
}

/// Convierte una entrada de `magnet/status` en `DownloadItem`.
fn download_of(entry: &Value) -> super::DownloadItem {
    let id = entry["id"].as_i64().map(|value| value.to_string()).unwrap_or_default();
    let name = entry["filename"]
        .as_str()
        .or_else(|| entry["name"].as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let size = entry_size(entry);
    let state = entry["status"].as_str().unwrap_or("").trim().to_string();
    let (status, label) = if magnet_ready(entry) {
        ("ready", "Listo".to_string())
    } else if state.to_ascii_lowercase().contains("error") {
        ("error", if state.is_empty() { "Error".to_string() } else { state.clone() })
    } else {
        ("downloading", if state.is_empty() { "Descargando".to_string() } else { state.clone() })
    };
    let progress = if status == "ready" {
        100.0
    } else {
        let done = entry["downloaded"]
            .as_f64()
            .or_else(|| entry["downloaded"].as_u64().map(|value| value as f64))
            .unwrap_or(0.0);
        if size > 0 {
            percent(done / size as f64).unwrap_or(0.0)
        } else {
            0.0
        }
    };
    let speed = entry["downloadSpeed"]
        .as_u64()
        .or_else(|| entry["download_speed"].as_u64())
        .unwrap_or(0);
    let files = cloud_files(entry);
    super::DownloadItem {
        id,
        provider: super::Provider::AllDebrid.label().to_string(),
        kind: "torrent".to_string(),
        // El magnet guarda su hash: el enlace desbloqueado caduca, el magnet no.
        info_hash: entry_hash(entry).unwrap_or_default(),
        name,
        size_bytes: size,
        progress,
        speed_bytes_sec: speed,
        status: status.to_string(),
        status_label: label,
        files,
    }
}

/// Archivos de vídeo del magnet, con su enlace interno `l` para desbloquear.
fn cloud_files(entry: &Value) -> Vec<super::CloudFile> {
    let mut files = Vec::new();
    if let Some(items) = entry["files"].as_array() {
        for item in items {
            let name = item["n"]
                .as_str()
                .or_else(|| item["filename"].as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if name.is_empty() || !super::is_video(&name) {
                continue;
            }
            let id = item["l"].as_str().unwrap_or("").to_string();
            if id.is_empty() {
                continue;
            }
            files.push(super::CloudFile {
                id,
                name,
                size: item["s"].as_u64().unwrap_or(0),
            });
        }
    }
    files
}

fn magnet_entry(value: &Value) -> Option<&Value> {
    match &value["data"]["magnets"] {
        Value::Array(items) => items.first(),
        Value::Object(_) => Some(&value["data"]["magnets"]),
        _ => None,
    }
}

fn progress_hint(entry: &Value) -> String {
    let done = entry["downloaded"].as_u64();
    let total = entry["size"].as_u64().filter(|size| *size > 0);
    match (done, total) {
        (Some(done), Some(total)) => match percent(done as f64 / total as f64) {
            Some(value) => format!(" {value:.0}%"),
            None => String::new(),
        },
        _ => String::new(),
    }
}

fn collect_files(entry: &Value) -> Vec<Candidate> {
    let mut files = Vec::new();
    if let Some(items) = entry["files"].as_array() {
        for item in items {
            if let Some(link) = item["l"].as_str() {
                files.push(Candidate {
                    link: link.to_string(),
                    size: item["s"].as_u64().unwrap_or(0),
                    name: item["n"].as_str().unwrap_or("").to_string(),
                });
            }
        }
    }
    if files.is_empty() {
        if let Some(items) = entry["links"].as_array() {
            for item in items {
                if let Some(link) = item["link"].as_str() {
                    files.push(Candidate {
                        link: link.to_string(),
                        size: item["size"].as_u64().unwrap_or(0),
                        name: item["filename"].as_str().unwrap_or("").to_string(),
                    });
                }
            }
        }
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn acepta_files_de_v4_1_y_links_antiguos() {
        let v41 = json!({
            "files": [
                { "n": "a.mkv", "s": 10, "l": "https://cdn/a" },
                { "n": "b.nfo", "s": 1, "l": "https://cdn/b" }
            ]
        });
        let legacy = json!({
            "links": [{ "link": "https://cdn/c", "size": 20, "filename": "c.mp4" }]
        });
        assert_eq!(collect_files(&v41).len(), 2);
        assert_eq!(collect_files(&legacy)[0].name, "c.mp4");
    }

    #[test]
    fn la_nube_solo_incluye_magnets_ready() {
        let ready = "a".repeat(40);
        let queued = "b".repeat(40);
        let value = json!({
            "data": {
                "magnets": [
                    {
                        "hash": ready,
                        "filename": "Dune.2021.1080p.mkv",
                        "size": 1000,
                        "status": "Ready",
                        "files": [{ "n": "Dune.2021.1080p.mkv" }]
                    },
                    { "hash": queued, "filename": "En.cola.mkv", "status": "Downloading" }
                ]
            }
        });
        let items = cloud_of(&value);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].hash, ready);
        assert_eq!(items[0].files, vec!["Dune.2021.1080p.mkv"]);
        assert_eq!(items[0].provider, super::super::Provider::AllDebrid);
    }

    #[test]
    fn el_estado_puede_venir_como_objeto_o_lista() {
        let single = json!({ "data": { "magnets": { "status": "Ready", "id": 7 } } });
        let list = json!({ "data": { "magnets": [{ "status": "Downloading", "id": 7 }] } });
        assert_eq!(magnet_entry(&single).unwrap()["status"], "Ready");
        assert_eq!(magnet_entry(&list).unwrap()["status"], "Downloading");
        assert!(magnet_entry(&json!({ "data": {} })).is_none());
    }

    #[test]
    fn normaliza_un_magnet_ready_con_archivos_de_video() {
        let entry = json!({
            "id": 7,
            "filename": "Predator.mkv",
            "size": 1000,
            "status": "Ready",
            "files": [
                { "n": "Predator.mkv", "s": 900, "l": "https://api.alldebrid.com/d/abc" },
                { "n": "cover.jpg", "s": 100, "l": "https://api.alldebrid.com/d/xyz" }
            ]
        });
        let item = download_of(&entry);
        assert_eq!(item.id, "7");
        assert_eq!(item.status, "ready");
        assert_eq!(item.progress, 100.0);
        assert_eq!(item.files.len(), 1);
        assert_eq!(item.files[0].id, "https://api.alldebrid.com/d/abc");
    }

    #[test]
    fn calcula_el_porcentaje_de_descarga() {
        let entry = json!({ "downloaded": 2_500, "size": 10_000 });
        assert_eq!(progress_hint(&entry), " 25%");
        assert_eq!(progress_hint(&json!({ "downloaded": 1 })), "");
    }

    #[test]
    fn reconoce_los_errores_transitorios_de_alldebrid() {
        let queue = ApiError { code: "MAGNET_IN_QUEUE".into(), message: "".into() };
        let processing = ApiError { code: "MAGNET_PROCESSING".into(), message: "".into() };
        let auth = ApiError { code: "AUTH_BAD_APIKEY".into(), message: "".into() };
        assert!(queue.transient());
        assert!(processing.transient());
        assert!(!auth.transient());
    }

    #[test]
    fn el_flow_delayed_solo_reintenta_errores_de_preparacion() {
        let pending = ApiError { code: "DELAYED_SERVER_ERROR".into(), message: "".into() };
        let invalid = ApiError { code: "DELAYED_INVALID_ID".into(), message: "".into() };
        assert!(pending.delayed_pending());
        assert!(!invalid.delayed_pending());
    }

    #[test]
    fn lee_el_id_delayed_en_numero_o_texto() {
        assert_eq!(delayed_id(&json!({ "data": { "delayed": 42 } })).unwrap(), "42");
        assert_eq!(delayed_id(&json!({ "data": { "delayed": "abc" } })).unwrap(), "abc");
        assert!(delayed_id(&json!({ "data": { "delayed": "" } })).is_none());
        assert!(delayed_id(&json!({ "data": {} })).is_none());
    }

    #[test]
    fn recoge_nombres_y_tamano_del_path() {
        let path = json!([
            {
                "n": "Predator.1987.UNCUT.UHD.2160p.REMUX.HDR10.DV.TrueHD.5.1",
                "e": [{ "n": "predator.4k-kc.mkv", "s": 56_129_810_319_i64 }]
            }
        ]);
        let mut names = Vec::new();
        collect_path_names(&path, &mut names);
        assert_eq!(names.len(), 2);
        assert_eq!(path_size(&path, "predator.4k-kc.mkv"), 56_129_810_319);
        assert_eq!(path_size(&path, "no-existe.mkv"), 0);
    }

    #[test]
    fn acepta_streams_y_streaming() {
        let data = json!({
            "streams": [{ "link": "https://cdn/a.m3u8" }],
            "streaming": ["https://cdn/b.m3u8"]
        });
        let links = collect_streams(&data);
        assert_eq!(links, vec!["https://cdn/a.m3u8", "https://cdn/b.m3u8"]);
    }

    /// Prueba manual contra la API real:
    /// `$env:ALLDEBRID_API_KEY=...; $env:HOSTER_TEST_LINK=https://...;`
    /// `cargo test desbloquea_un_enlace_de_hoster_real -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "llama a la API real; requiere ALLDEBRID_API_KEY y HOSTER_TEST_LINK"]
    async fn desbloquea_un_enlace_de_hoster_real() {
        let key = std::env::var("ALLDEBRID_API_KEY").expect("falta ALLDEBRID_API_KEY");
        let link = std::env::var("HOSTER_TEST_LINK").expect("falta HOSTER_TEST_LINK");
        let client = Client::new(key).unwrap();
        let unlocked = client.unlock_hoster(&link).await.expect("unlock");
        let release = crate::release::parse(&unlocked.filename, "", unlocked.size, &[]);
        println!("url      = {}", unlocked.url);
        println!("filename = {}", unlocked.filename);
        println!("host     = {}", unlocked.host);
        println!("size     = {}", release.size_label);
        println!("summary  = {}", release.summary());
        println!("hdr      = {:?}", release.hdr);
        println!("audio    = {:?}", release.audio);
        assert!(unlocked.url.starts_with("http"));
        assert!(!unlocked.filename.is_empty(), "sin nombre de archivo");
    }

    #[tokio::test]
    #[ignore = "llama a la API real; requiere ALLDEBRID_API_KEY"]
    async fn los_enlaces_no_soportados_se_marcan_como_tales() {
        let key = std::env::var("ALLDEBRID_API_KEY").expect("falta ALLDEBRID_API_KEY");
        let client = Client::new(key).unwrap();
        let err = client
            .unlock_hoster("https://test-streams.mux.dev/x36xhzz/x36xhzz.m3u8")
            .await
            .expect_err("un HLS público no debe desbloquearse");
        println!("{err}");
        assert!(err.unsupported(), "código inesperado: {}", err.code);
    }
}

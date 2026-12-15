//! TorBox · API v1 (`https://api.torbox.app/v1/api`).
//!
//! Flujo: `POST torrents/createtorrent` (multipart con el magnet) ->
//! `GET torrents/mylist?id=…&bypass_cache=true` hasta `download_finished` ->
//! `GET torrents/requestdl?token=…&torrent_id=…&file_id=…` para el enlace CDN.
//!
//! Autenticación: cabecera `Authorization: Bearer <API key>`; `requestdl`
//! además exige el token en la query (así funciona su API).

use super::{client, percent, Account, ResolvedStream, UnlockError, UnlockedLink};
use serde_json::Value;
use std::time::Duration;

const API: &str = "https://api.torbox.app/v1/api";
const POLL: Duration = Duration::from_secs(4);
const MAX_POLLS: usize = 75;

pub struct Client {
    http: reqwest::Client,
    key: String,
}

/// Entrada de `mylist.data.files`, con el id que pide `requestdl`.
struct TorrentFile {
    id: i64,
    size: u64,
    name: String,
}

impl Client {
    pub fn new(key: impl Into<String>) -> Result<Self, String> {
        let key = key.into().trim().to_string();
        if key.is_empty() {
            return Err("falta la API key de TorBox".into());
        }
        Ok(Self { http: client(30)?, key })
    }

    pub async fn resolve(
        &self,
        magnet: &str,
        notify: &mut (dyn FnMut(&str) + Send),
    ) -> Result<ResolvedStream, String> {
        self.resolve_cached(magnet, false, notify, None, None).await
    }

    /// Como `resolve`, pero `only_cached` añade el torrent con
    /// `add_only_if_cached`: si TorBox no lo tiene en caché no se descarga nada.
    pub async fn resolve_cached(
        &self,
        magnet: &str,
        only_cached: bool,
        notify: &mut (dyn FnMut(&str) + Send),
        season: Option<u32>,
        episode: Option<u32>,
    ) -> Result<ResolvedStream, String> {
        let torrent_id = self.create_torrent(magnet, only_cached).await?;
        notify(&format!("Torrent {torrent_id} aceptado; TorBox lo está preparando…"));

        let (files, torrent_name) = self.wait_ready(torrent_id, notify).await?;
        let pick = pick_file(&files, season, episode)
            .ok_or_else(|| "el torrent no contiene ningún archivo reproducible".to_string())?;

        notify(&format!("Pidiendo enlace de descarga para {}…", pick.name));
        let url = self.request_link(torrent_id, pick.id).await?;
        let filename = if pick.name.is_empty() { torrent_name } else { pick.name.clone() };
        Ok(ResolvedStream { url, filename, size: pick.size })
    }

    /// Hashes (en minúsculas) que ya están en la caché de TorBox.
    ///
    /// `checkcached` acepta varios hashes por petición y solo devuelve los que
    /// están; se trocea en lotes de 50 para no pasarse del límite del endpoint.
    pub async fn cached_hashes(&self, hashes: &[String]) -> Result<Vec<String>, String> {
        let mut cached = Vec::new();
        for chunk in hashes.chunks(50) {
            let joined = chunk.join(",");
            let mut attempt = 0u32;
            let value = loop {
                let response = self
                    .http
                    .get(format!("{API}/torrents/checkcached"))
                    .query(&[("hash", joined.as_str()), ("format", "object")])
                    .bearer_auth(&self.key)
                    .send()
                    .await
                    .map_err(|err| format!("no pude consultar la caché de TorBox: {err}"))?;
                match self.json(response).await {
                    Ok(value) => break value,
                    Err(err) if attempt < 4 && transient(&err) => {
                        attempt += 1;
                        tokio::time::sleep(backoff(attempt)).await;
                    }
                    Err(err) => return Err(err),
                }
            };
            if let Some(object) = value["data"].as_object() {
                cached.extend(object.keys().map(|hash| hash.to_ascii_lowercase()));
            }
        }
        Ok(cached)
    }

    /// Hashes MD5 (del enlace NZB) que ya están en la caché Usenet de TorBox.
    pub async fn usenet_cached_hashes(&self, hashes: &[String]) -> Result<Vec<String>, String> {
        if hashes.is_empty() {
            return Ok(Vec::new());
        }
        let mut cached = Vec::new();
        for chunk in hashes.chunks(80) {
            let joined = chunk.join(",");
            let response = self
                .http
                .get(format!("{API}/usenet/checkcached"))
                .query(&[("hash", joined.as_str()), ("format", "object")])
                .bearer_auth(&self.key)
                .send()
                .await
                .map_err(|err| format!("no pude consultar la caché Usenet de TorBox: {err}"))?;
            let value = self.json(response).await?;
            if let Some(object) = value["data"].as_object() {
                cached.extend(object.keys().map(|hash| hash.to_ascii_lowercase()));
            }
        }
        Ok(cached)
    }

    /// Añade el magnet a la cuenta sin esperar a que termine.
    pub async fn enqueue(&self, magnet: &str) -> Result<i64, String> {
        self.create_torrent(magnet, false).await
    }

    /// Añade un NZB. Con `only_cached` TorBox lo rechaza si no está ya en caché.
    pub async fn create_usenet(&self, nzb_url: &str, only_cached: bool) -> Result<i64, String> {
        let response = self
            .http
            .post(format!("{API}/usenet/createusenetdownload"))
            .bearer_auth(&self.key)
            .multipart(
                reqwest::multipart::Form::new()
                    .text("link", nzb_url.to_string())
                    .text("add_only_if_cached", if only_cached { "true" } else { "false" }.to_string()),
            )
            .send()
            .await
            .map_err(|err| format!("no pude enviar el NZB a TorBox: {err}"))?;
        let value = self.json(response).await?;
        usenet_id(&value).ok_or_else(|| "TorBox no devolvió el id del NZB".to_string())
    }

    /// Resuelve un NZB a un enlace. Elige el vídeo del episodio si el pack trae varios.
    pub async fn resolve_usenet(
        &self,
        nzb_url: &str,
        only_cached: bool,
        notify: &mut (dyn FnMut(&str) + Send),
        season: Option<u32>,
        episode: Option<u32>,
    ) -> Result<ResolvedStream, String> {
        let id = self.create_usenet(nzb_url, only_cached).await?;
        notify(&format!("NZB {id} aceptado; TorBox lo está preparando…"));
        let (files, name) = self.wait_usenet(id, notify).await?;
        let pick = pick_file(&files, season, episode)
            .ok_or_else(|| "el NZB no contiene ningún archivo reproducible".to_string())?;
        notify(&format!("Pidiendo enlace de descarga para {}…", pick.name));
        let url = self.request_usenet_link(id, pick.id).await?;
        let filename = if pick.name.is_empty() { name } else { pick.name.clone() };
        Ok(ResolvedStream { url, filename, size: pick.size })
    }

    /// Hashes (en minúsculas) de los torrents que el usuario ya tiene en su
    /// cuenta (`torrents/mylist` sin `id` devuelve la lista completa).
    ///
    /// Sirve para no repetir en el panel de fuentes lo que el usuario ya añadió
    /// a mano: se excluye antes de aplicar el cupo por resolución.
    pub async fn account_hashes(&self) -> Result<Vec<String>, String> {
        Ok(hashes_of(&self.mylist().await?))
    }

    /// Torrents ya terminados de la cuenta, con nombre y archivos.
    pub async fn cloud_items(&self) -> Result<Vec<super::CloudItem>, String> {
        Ok(cloud_of(&self.mylist().await?))
    }

    /// Descargas unificadas de TorBox (torrents y usenet) con progreso, velocidad y archivos.
    pub async fn list_downloads(&self) -> Result<Vec<super::DownloadItem>, String> {
        let (torrents, usenet) = tokio::join!(self.mylist(), self.usenet_mylist());
        let torrents = torrents?;
        let usenet = usenet?;
        let mut items = Vec::new();
        for entry in list_entries(&torrents) {
            if let Some(item) = download_of(entry, "torrent") {
                items.push(item);
            }
        }
        for entry in list_entries(&usenet) {
            if let Some(item) = download_of(entry, "usenet") {
                items.push(item);
            }
        }
        Ok(items)
    }

    /// Enlace directo de un torrent o NZB ya en la nube (listo para `mpv`).
    pub async fn resolve_download(
        &self,
        kind: &str,
        item_id: &str,
        file_id: Option<&str>,
    ) -> Result<String, String> {
        let file_id = file_id.ok_or_else(|| "elige un archivo de la descarga".to_string())?;
        if kind == "usenet" {
            return self.request_usenet_link_str(item_id, file_id).await;
        }
        self.request_link_str(item_id, file_id).await
    }

    /// Elimina un torrent o NZB de la nube de TorBox.
    ///
    /// `controltorrent` / `controlusenetdownload` esperan un **cuerpo JSON**
    /// (`{"torrent_id": 123, "operation": "delete"}`) con el id como número;
    /// mandarlo por query devolvía un 422 de validación.
    pub async fn delete_download(&self, kind: &str, item_id: &str) -> Result<(), String> {
        let id: i64 = item_id
            .trim()
            .parse()
            .map_err(|_| "el id de TorBox no es numérico".to_string())?;
        let (endpoint, body) = if kind == "usenet" {
            (
                format!("{API}/usenet/controlusenetdownload"),
                serde_json::json!({ "usenet_id": id, "operation": "delete" }),
            )
        } else {
            (
                format!("{API}/torrents/controltorrent"),
                serde_json::json!({ "torrent_id": id, "operation": "delete", "all": false }),
            )
        };
        let response = self
            .http
            .post(endpoint)
            .json(&body)
            .bearer_auth(&self.key)
            .send()
            .await
            .map_err(|err| format!("no pude borrar la descarga de TorBox: {err}"))?;
        self.json(response).await?;
        Ok(())
    }

    async fn request_link_str(&self, torrent_id: &str, file_id: &str) -> Result<String, String> {
        let response = self
            .http
            .get(format!("{API}/torrents/requestdl"))
            .query(&[
                ("token", self.key.as_str()),
                ("torrent_id", torrent_id),
                ("file_id", file_id),
            ])
            .bearer_auth(&self.key)
            .send()
            .await
            .map_err(|err| format!("no pude pedir el enlace a TorBox: {err}"))?;
        let value = self.json(response).await?;
        value["data"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| "TorBox no devolvió el enlace de descarga".to_string())
    }

    async fn request_usenet_link_str(&self, usenet_id: &str, file_id: &str) -> Result<String, String> {
        let response = self
            .http
            .get(format!("{API}/usenet/requestdl"))
            .query(&[
                ("token", self.key.as_str()),
                ("usenet_id", usenet_id),
                ("file_id", file_id),
            ])
            .bearer_auth(&self.key)
            .send()
            .await
            .map_err(|err| format!("no pude pedir el enlace Usenet a TorBox: {err}"))?;
        let value = self.json(response).await?;
        value["data"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| "TorBox no devolvió el enlace del NZB".to_string())
    }

    async fn usenet_mylist(&self) -> Result<Value, String> {
        let response = self
            .http
            .get(format!("{API}/usenet/mylist"))
            .query(&[("bypass_cache", "true")])
            .bearer_auth(&self.key)
            .send()
            .await
            .map_err(|err| format!("no pude consultar la lista Usenet de TorBox: {err}"))?;
        self.json(response).await
    }

    async fn mylist(&self) -> Result<Value, String> {
        let mut attempt = 0u32;
        loop {
            let response = self
                .http
                .get(format!("{API}/torrents/mylist"))
                .query(&[("bypass_cache", "true")])
                .bearer_auth(&self.key)
                .send()
                .await
                .map_err(|err| format!("no pude consultar tu lista de TorBox: {err}"))?;
            match self.json(response).await {
                Ok(value) => return Ok(value),
                Err(err) if attempt < 4 && transient(&err) => {
                    attempt += 1;
                    tokio::time::sleep(backoff(attempt)).await;
                }
                Err(err) => return Err(err),
            }
        }
    }

    /// Desbloquea un enlace de hoster con las descargas web de TorBox:
    /// `webdl/createwebdownload` → `webdl/mylist` (sondeo) → `webdl/requestdl`.
    pub async fn unlock_hoster(&self, link: &str) -> Result<UnlockedLink, UnlockError> {
        let link = link.trim();
        if !(link.starts_with("http://") || link.starts_with("https://")) {
            return Err(UnlockError::new("LINK_INVALID", "el enlace no es http(s)"));
        }

        let id = self.create_webdl(link).await?;
        let (files, _) = self.wait_webdl(id).await?;
        let pick = files
            .iter()
            .filter(|file| super::is_video(&file.name))
            .max_by_key(|file| file.size)
            .or_else(|| files.iter().max_by_key(|file| file.size))
            .ok_or_else(|| {
                UnlockError::new("LINK_EMPTY", "TorBox no expone archivos para ese enlace")
            })?;

        let url = self.request_webdl_link(id, pick.id).await?;
        Ok(UnlockedLink {
            url,
            filename: pick.name.clone(),
            size: pick.size,
            host: host_of(link),
            streams: Vec::new(),
        })
    }

    async fn create_webdl(&self, link: &str) -> Result<i64, UnlockError> {
        let response = self
            .http
            .post(format!("{API}/webdl/createwebdownload"))
            .bearer_auth(&self.key)
            .form(&[("link", link)])
            .send()
            .await
            .map_err(|err| UnlockError::new("NETWORK", err.to_string()))?;
        let value = self.unlock_json(response).await?;
        value["data"]["webdownload_id"]
            .as_i64()
            .or_else(|| value["data"]["id"].as_i64())
            .ok_or_else(|| {
                UnlockError::new("LINK_EMPTY", "TorBox no devolvió el id de la descarga web")
            })
    }

    async fn wait_webdl(&self, web_id: i64) -> Result<(Vec<TorrentFile>, String), UnlockError> {
        let id = web_id.to_string();
        for _ in 1..=MAX_POLLS {
            let response = self
                .http
                .get(format!("{API}/webdl/mylist"))
                .query(&[("bypass_cache", "true"), ("id", id.as_str())])
                .bearer_auth(&self.key)
                .send()
                .await
                .map_err(|err| UnlockError::new("NETWORK", err.to_string()))?;
            let value = self.unlock_json(response).await?;
            let entry = torrent_entry(&value).ok_or_else(|| {
                UnlockError::new("LINK_EMPTY", "TorBox no devolvió el estado de la descarga web")
            })?;

            let state = entry["download_state"].as_str().unwrap_or("");
            let finished = entry["download_finished"].as_bool().unwrap_or(false)
                || state.eq_ignore_ascii_case("cached")
                || state.eq_ignore_ascii_case("completed");
            if finished {
                let files = collect_files(entry);
                if files.is_empty() {
                    return Err(UnlockError::new(
                        "LINK_EMPTY",
                        "la descarga web está lista pero no expone archivos",
                    ));
                }
                return Ok((files, entry["name"].as_str().unwrap_or("").to_string()));
            }
            if state.to_ascii_lowercase().contains("error") {
                return Err(UnlockError::new(
                    "HOSTER_UNSUPPORTED",
                    format!("TorBox no pudo preparar el enlace: {state}"),
                ));
            }
            tokio::time::sleep(POLL).await;
        }
        Err(UnlockError::new(
            "LINK_TIMEOUT",
            "TorBox sigue preparando el enlace; reinténtalo en unos minutos",
        ))
    }

    async fn request_webdl_link(&self, web_id: i64, file_id: i64) -> Result<String, UnlockError> {
        let web_id = web_id.to_string();
        let file_id = file_id.to_string();
        let response = self
            .http
            .get(format!("{API}/webdl/requestdl"))
            .query(&[
                ("token", self.key.as_str()),
                ("web_id", web_id.as_str()),
                ("file_id", file_id.as_str()),
            ])
            .bearer_auth(&self.key)
            .send()
            .await
            .map_err(|err| UnlockError::new("NETWORK", err.to_string()))?;
        let value = self.unlock_json(response).await?;
        value["data"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| UnlockError::new("LINK_EMPTY", "TorBox no devolvió el enlace de descarga"))
    }

    /// Variante de `json` para el flujo de hosters: clasifica los errores para
    /// que la fachada sepa cuándo probar con otro proveedor.
    async fn unlock_json(&self, response: reqwest::Response) -> Result<Value, UnlockError> {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        let value: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let detail = value["detail"]
            .as_str()
            .or_else(|| value["error"].as_str())
            .map(str::to_string)
            .unwrap_or_else(|| body.chars().take(140).collect());

        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err(UnlockError::new(
                "AUTH",
                "TorBox rechazó la API key: revísala en Ajustes → Servicios",
            ));
        }
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err(UnlockError::new(
                "SLOW_DOWN",
                "TorBox limitó las peticiones: espera unos segundos",
            ));
        }
        if !status.is_success() || value["success"].as_bool() == Some(false) {
            let lower = detail.to_ascii_lowercase();
            let unsupported = lower.contains("unsupported")
                || lower.contains("not supported")
                || lower.contains("hoster")
                || lower.contains("web download");
            return Err(if unsupported {
                UnlockError::new("HOSTER_UNSUPPORTED", detail)
            } else {
                UnlockError::new("HTTP_ERROR", format!("TorBox: {detail}"))
            });
        }
        Ok(value)
    }

    pub async fn account(&self) -> Result<Account, String> {
        let response = self
            .http
            .get(format!("{API}/user/me"))
            .query(&[("settings", "false")])
            .bearer_auth(&self.key)
            .send()
            .await
            .map_err(|err| format!("no pude conectar con TorBox: {err}"))?;
        let value = self.json(response).await?;

        let user = &value["data"];
        let email = user["email"].as_str().unwrap_or("").to_string();
        if email.is_empty() {
            return Err("TorBox no devolvió los datos de la cuenta".into());
        }
        let plan_code = user["plan"].as_i64().unwrap_or(0);
        let subscribed = user["is_subscribed"].as_bool().unwrap_or(plan_code > 0);
        Ok(Account {
            // TorBox identifica la cuenta por email.
            username: email.clone(),
            email,
            plan: plan_label(plan_code).to_string(),
            premium: subscribed || plan_code > 0,
            expires_at: user["premium_expires_at"].as_str().map(str::to_string),
        })
    }

    async fn create_torrent(&self, magnet: &str, only_cached: bool) -> Result<i64, String> {
        let form = reqwest::multipart::Form::new()
            .text("magnet", magnet.to_string())
            .text("seed", "1")
            .text("allow_zip", "false")
            .text("add_only_if_cached", if only_cached { "true" } else { "false" });

        let response = self
            .http
            .post(format!("{API}/torrents/createtorrent"))
            .bearer_auth(&self.key)
            .multipart(form)
            .send()
            .await
            .map_err(|err| format!("no pude conectar con TorBox: {err}"))?;

        let value = self.json(response).await?;
        value["data"]["torrent_id"]
            .as_i64()
            .ok_or_else(|| "TorBox no devolvió el id del torrent".to_string())
    }

    async fn wait_ready(
        &self,
        torrent_id: i64,
        notify: &mut (dyn FnMut(&str) + Send),
    ) -> Result<(Vec<TorrentFile>, String), String> {
        let id = torrent_id.to_string();
        for attempt in 1..=MAX_POLLS {
            let response = self
                .http
                .get(format!("{API}/torrents/mylist"))
                .query(&[("bypass_cache", "true"), ("id", id.as_str())])
                .bearer_auth(&self.key)
                .send()
                .await
                .map_err(|err| format!("no pude consultar el torrent en TorBox: {err}"))?;
            let value = self.json(response).await?;
            let torrent = torrent_entry(&value)
                .ok_or_else(|| "TorBox no devolvió el estado del torrent".to_string())?;

            let state = torrent["download_state"].as_str().unwrap_or("");
            let finished = torrent["download_finished"].as_bool().unwrap_or(false);
            let name = torrent["name"].as_str().unwrap_or("").to_string();

            if finished || state.eq_ignore_ascii_case("cached") {
                let files = collect_files(torrent);
                if files.is_empty() {
                    return Err("el torrent está listo pero no expone archivos".into());
                }
                return Ok((files, name));
            }
            if state.to_ascii_lowercase().contains("error") {
                return Err(format!("TorBox no pudo preparar el torrent: {state}"));
            }

            let progress = percent(torrent["progress"].as_f64().unwrap_or(0.0))
                .map(|value| format!(" {value:.0}%"))
                .unwrap_or_default();
            notify(&format!(
                "TorBox: {} ({attempt}/{MAX_POLLS}){progress}",
                if state.is_empty() { "preparando" } else { state }
            ));
            tokio::time::sleep(POLL).await;
        }
        Err("el magnet sigue descargándose en TorBox; reinténtalo en unos minutos".into())
    }

    async fn request_link(&self, torrent_id: i64, file_id: i64) -> Result<String, String> {
        let torrent_id = torrent_id.to_string();
        let file_id = file_id.to_string();
        let mut attempt = 0u32;
        let value = loop {
            let response = self
                .http
                .get(format!("{API}/torrents/requestdl"))
                .query(&[
                    ("token", self.key.as_str()),
                    ("torrent_id", torrent_id.as_str()),
                    ("file_id", file_id.as_str()),
                ])
                .bearer_auth(&self.key)
                .send()
                .await
                .map_err(|err| format!("no pude pedir el enlace a TorBox: {err}"))?;
            match self.json(response).await {
                Ok(value) => break value,
                Err(err) if attempt < 4 && transient(&err) => {
                    attempt += 1;
                    tokio::time::sleep(backoff(attempt)).await;
                }
                Err(err) => return Err(err),
            }
        };
        value["data"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| "TorBox no devolvió el enlace de descarga".to_string())
    }

    async fn wait_usenet(
        &self,
        usenet_id: i64,
        notify: &mut (dyn FnMut(&str) + Send),
    ) -> Result<(Vec<TorrentFile>, String), String> {
        let id = usenet_id.to_string();
        for attempt in 1..=MAX_POLLS {
            let response = self
                .http
                .get(format!("{API}/usenet/mylist"))
                .query(&[("bypass_cache", "true"), ("id", id.as_str())])
                .bearer_auth(&self.key)
                .send()
                .await
                .map_err(|err| format!("no pude consultar el NZB en TorBox: {err}"))?;
            let value = self.json(response).await?;
            let item = torrent_entry(&value)
                .ok_or_else(|| "TorBox no devolvió el estado del NZB".to_string())?;
            let state = item["download_state"].as_str().unwrap_or("");
            let finished = item["download_finished"].as_bool().unwrap_or(false);
            let name = item["name"].as_str().unwrap_or("").to_string();
            if finished || state.eq_ignore_ascii_case("cached") || state.eq_ignore_ascii_case("completed") {
                let files = collect_files(item);
                if files.is_empty() {
                    return Err("el NZB está listo pero no expone archivos".into());
                }
                return Ok((files, name));
            }
            if state.to_ascii_lowercase().contains("error") {
                return Err(format!("TorBox no pudo preparar el NZB: {state}"));
            }
            notify(&format!("TorBox News: {state} ({attempt}/{MAX_POLLS})"));
            tokio::time::sleep(POLL).await;
        }
        Err("el NZB sigue descargándose en TorBox; reinténtalo en unos minutos".into())
    }

    async fn request_usenet_link(&self, usenet_id: i64, file_id: i64) -> Result<String, String> {
        let usenet_id = usenet_id.to_string();
        let file_id = file_id.to_string();
        let response = self
            .http
            .get(format!("{API}/usenet/requestdl"))
            .query(&[
                ("token", self.key.as_str()),
                ("usenet_id", usenet_id.as_str()),
                ("file_id", file_id.as_str()),
            ])
            .bearer_auth(&self.key)
            .send()
            .await
            .map_err(|err| format!("no pude pedir el enlace Usenet a TorBox: {err}"))?;
        let value = self.json(response).await?;
        value["data"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| "TorBox no devolvió el enlace del NZB".to_string())
    }

    /// TorBox usa `{success, error, detail, data}` también en los errores.
    async fn json(&self, response: reqwest::Response) -> Result<Value, String> {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        let value: Value = serde_json::from_str(&body).unwrap_or(Value::Null);

        let detail = value["detail"]
            .as_str()
            .or_else(|| value["error"].as_str())
            .map(str::to_string)
            .unwrap_or_else(|| body.chars().take(120).collect());

        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err(format!(
                "TorBox rechazó la API key ({}): revísala en Ajustes → Servicios",
                status.as_u16()
            ));
        }
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err("TorBox limitó las peticiones (429): espera unos segundos".into());
        }
        let code = value["error"].as_str().unwrap_or("");
        if code.contains("NOT_CACHED") {
            return Err(
                "el torrent no está en caché en TorBox: no se añade ni se descarga".into(),
            );
        }
        if !status.is_success() {
            return Err(format!("TorBox respondió {}: {detail}", status.as_u16()));
        }
        if value["success"].as_bool() == Some(false) {
            return Err(format!("TorBox: {detail}"));
        }
        Ok(value)
    }
}

/// ¿Merece la pena reintentar? TorBox limita por ráfagas y también devuelve
/// `503` mientras sus CDN se recolocan.
fn transient(err: &str) -> bool {
    err.contains("(429)") || err.contains("respondió 5")
}

/// Espera creciente entre reintentos: 400 ms, 800 ms, 1,6 s, 3,2 s.
fn backoff(attempt: u32) -> Duration {
    Duration::from_millis(400 * 2u64.pow(attempt.saturating_sub(1).min(3)))
}

/// `mylist?id=` devuelve un objeto; la lista completa devuelve un array.
fn torrent_entry(value: &Value) -> Option<&Value> {
    match &value["data"] {
        Value::Object(_) => Some(&value["data"]),
        Value::Array(items) => items.first(),
        _ => None,
    }
}

/// Hashes válidos de `mylist` (`data` en lista u objeto), sin duplicados.
///
/// La API devuelve el hash tal cual se añadió; se normaliza a minúsculas para
/// poder compararlo con los de Torrentio. Los torrents sin `hash` (descargas
/// web) se ignoran.
fn list_entries(value: &Value) -> Vec<&Value> {
    match &value["data"] {
        Value::Array(items) => items.iter().collect(),
        Value::Object(_) => vec![&value["data"]],
        _ => Vec::new(),
    }
}

fn torrent_ready(entry: &Value) -> bool {
    if entry["download_finished"].as_bool() == Some(true) {
        return true;
    }
    matches!(
        entry["download_state"].as_str().unwrap_or("").to_ascii_lowercase().as_str(),
        "cached" | "completed" | "complete" | "downloaded"
    )
}

fn file_names(entry: &Value) -> Vec<String> {
    entry["files"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    item["name"]
                        .as_str()
                        .or_else(|| item["short_name"].as_str())
                        .map(str::trim)
                        .filter(|name| !name.is_empty())
                        .map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn json_size(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_i64().filter(|size| *size > 0).map(|size| size as u64))
        .or_else(|| value.as_f64().filter(|size| size.is_finite() && *size > 0.0).map(|size| size as u64))
        .unwrap_or(0)
}

/// Torrents terminados de `mylist`, con hash de 40 hex.
fn cloud_of(value: &Value) -> Vec<super::CloudItem> {
    let mut items = Vec::new();
    for entry in list_entries(value) {
        if !torrent_ready(entry) {
            continue;
        }
        let Some(hash) = entry["hash"].as_str() else { continue };
        let hash = hash.trim().to_ascii_lowercase();
        if hash.len() != 40 || !hash.chars().all(|ch| ch.is_ascii_hexdigit()) {
            continue;
        }
        if items.iter().any(|item: &super::CloudItem| item.hash == hash) {
            continue;
        }
        let name = entry["name"].as_str().unwrap_or("").trim().to_string();
        items.push(super::CloudItem {
            hash,
            name,
            size: json_size(&entry["size"]),
            files: file_names(entry),
            provider: super::Provider::TorBox,
        });
    }
    items
}

fn hashes_of(value: &Value) -> Vec<String> {
    let entries = list_entries(value);
    let mut hashes = Vec::new();
    for entry in entries {
        let Some(hash) = entry["hash"].as_str() else {
            continue;
        };
        let hash = hash.trim().to_ascii_lowercase();
        if hash.len() == 40 && hash.chars().all(|ch| ch.is_ascii_hexdigit()) && !hashes.contains(&hash)
        {
            hashes.push(hash);
        }
    }
    hashes
}

fn usenet_id(value: &Value) -> Option<i64> {
    value["data"]["usenetdownload_id"]
        .as_i64()
        .or_else(|| value["data"]["usenet_id"].as_i64())
        .or_else(|| value["data"]["id"].as_i64())
        .or_else(|| value["data"].as_i64())
}

fn collect_files(torrent: &Value) -> Vec<TorrentFile> {
    torrent["files"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let id = item["id"].as_i64()?;
                    Some(TorrentFile {
                        id,
                        size: item["size"].as_u64().unwrap_or(0),
                        name: item["name"]
                            .as_str()
                            .or_else(|| item["short_name"].as_str())
                            .unwrap_or("")
                            .to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn pick_file(files: &[TorrentFile], season: Option<u32>, episode: Option<u32>) -> Option<&TorrentFile> {
    super::pick_indexed(files, |file| file.name.as_str(), |file| file.size, season, episode)
}

/// Convierte una entrada de `mylist` (torrent o usenet) en `DownloadItem`.
fn download_of(entry: &Value, kind: &str) -> Option<super::DownloadItem> {
    let id = entry["id"]
        .as_i64()
        .or_else(|| entry["usenet_id"].as_i64())
        .or_else(|| entry["torrent_id"].as_i64())?
        .to_string();
    let name = entry["name"].as_str().unwrap_or("").trim().to_string();
    let size = json_size(&entry["size"]);
    let state = entry["download_state"].as_str().unwrap_or("").trim().to_string();
    let finished = torrent_ready(entry);
    let (status, label) = if finished {
        ("ready", "Listo".to_string())
    } else if state.to_ascii_lowercase().contains("error") {
        ("error", if state.is_empty() { "Error".to_string() } else { state.clone() })
    } else {
        ("downloading", if state.is_empty() { "Descargando".to_string() } else { state.clone() })
    };
    let progress = if finished {
        100.0
    } else {
        percent(entry["progress"].as_f64().unwrap_or(0.0)).unwrap_or(0.0)
    };
    let speed = entry["download_speed"]
        .as_u64()
        .or_else(|| entry["downloadSpeed"].as_u64())
        .unwrap_or(0);
    let files = cloud_files(entry);
    // Un torrent conserva su hash aunque el enlace del CDN caduque.
    let info_hash = if kind == "torrent" {
        entry["hash"]
            .as_str()
            .map(|hash| hash.trim().to_ascii_lowercase())
            .filter(|hash| hash.len() == 40 && hash.chars().all(|ch| ch.is_ascii_hexdigit()))
            .unwrap_or_default()
    } else {
        String::new()
    };
    Some(super::DownloadItem {
        id,
        provider: super::Provider::TorBox.label().to_string(),
        kind: kind.to_string(),
        info_hash,
        name,
        size_bytes: size,
        progress,
        speed_bytes_sec: speed,
        status: status.to_string(),
        status_label: label,
        files,
    })
}

/// Archivos de vídeo de la entrada, con el `file_id` que pide `requestdl`.
fn cloud_files(entry: &Value) -> Vec<super::CloudFile> {
    entry["files"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let name = item["name"]
                        .as_str()
                        .or_else(|| item["short_name"].as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    if name.is_empty() || !super::is_video(&name) {
                        return None;
                    }
                    let id = item["id"].as_i64()?.to_string();
                    Some(super::CloudFile {
                        id,
                        name,
                        size: json_size(&item["size"]),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn host_of(link: &str) -> String {
    reqwest::Url::parse(link)
        .ok()
        .and_then(|url| {
            url.host_str()
                .map(|host| host.trim_start_matches("www.").to_string())
        })
        .unwrap_or_default()
}

fn plan_label(code: i64) -> &'static str {
    match code {
        1 => "Essential",
        2 => "Pro",
        3 => "Standard",
        _ => "Gratis",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn lee_los_archivos_del_torrent() {
        let torrent = json!({
            "files": [
                { "id": 3, "name": "Pelicula.2160p.mkv", "size": 42_000 },
                { "id": 4, "name": "subs.srt", "size": 900 },
                { "id": 5, "short_name": "extra.nfo", "size": 2 }
            ]
        });
        let files = collect_files(&torrent);
        assert_eq!(files.len(), 3);
        assert_eq!(pick_file(&files, None, None).unwrap().id, 3);
        let pack = vec![
            TorrentFile { id: 1, size: 9_000, name: "Show.S01E01.mkv".into() },
            TorrentFile { id: 2, size: 4_000, name: "Show.1x04.mkv".into() },
        ];
        assert_eq!(pick_file(&pack, Some(1), Some(4)).unwrap().id, 2);
        assert_eq!(files[2].name, "extra.nfo");
    }

    #[test]
    fn el_estado_puede_venir_como_objeto_o_lista() {
        let single = json!({ "data": { "id": 9, "download_state": "cached" } });
        let list = json!({ "data": [{ "id": 9, "download_state": "downloading" }] });
        assert_eq!(torrent_entry(&single).unwrap()["download_state"], "cached");
        assert_eq!(torrent_entry(&list).unwrap()["download_state"], "downloading");
        assert!(torrent_entry(&json!({ "data": null })).is_none());
    }

    #[test]
    fn lee_los_hashes_de_mylist_sin_duplicados() {
        let upper = "913B4FD6A95EB24C59B3AFAFDB35CCDC49C2887A";
        let lower = upper.to_ascii_lowercase();
        let value = json!({
            "data": [
                { "id": 1, "hash": upper },
                { "id": 2, "hash": format!(" {upper} ") },
                { "id": 3, "hash": "" },
                { "id": 4, "hash": "no-es-un-hash" },
                { "id": 5, "name": "descarga web sin hash" }
            ]
        });
        assert_eq!(hashes_of(&value), vec![lower.clone()]);
        // `mylist?id=` responde un objeto suelto.
        let single = json!({ "data": { "hash": lower.clone() } });
        assert_eq!(hashes_of(&single), vec![lower]);
        assert!(hashes_of(&json!({ "data": null })).is_empty());
    }

    #[test]
    fn traduce_los_planes_de_torbox() {
        assert_eq!(plan_label(0), "Gratis");
        assert_eq!(plan_label(1), "Essential");
        assert_eq!(plan_label(2), "Pro");
        assert_eq!(plan_label(3), "Standard");
        assert_eq!(plan_label(42), "Gratis");
    }

    #[test]
    fn la_nube_solo_incluye_torrents_terminados() {
        let ready = "a".repeat(40);
        let pending = "b".repeat(40);
        let value = json!({
            "data": [
                {
                    "hash": ready,
                    "name": "Dune.2021.1080p.mkv",
                    "size": 1000,
                    "download_finished": true,
                    "files": [{ "name": "Dune.2021.1080p.mkv" }]
                },
                {
                    "hash": pending,
                    "name": "Todavia.bajando.mkv",
                    "download_state": "downloading",
                    "download_finished": false
                }
            ]
        });
        let items = cloud_of(&value);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].hash, ready);
        assert_eq!(items[0].name, "Dune.2021.1080p.mkv");
        assert_eq!(items[0].files, vec!["Dune.2021.1080p.mkv"]);
        assert_eq!(items[0].provider, super::super::Provider::TorBox);
    }

    #[test]
    fn extrae_el_host_del_enlace_del_hoster() {
        assert_eq!(host_of("https://1fichier.com/?abc"), "1fichier.com");
        assert_eq!(host_of("https://www.rapidgator.net/file/x"), "rapidgator.net");
        assert_eq!(host_of("no-es-url"), "");
    }

    #[test]
    fn normaliza_una_descarga_en_curso_con_archivos_de_video() {
        let entry = json!({
            "id": 12,
            "name": "Show.2026.S01",
            "size": 1000,
            "download_state": "downloading",
            "progress": 0.42,
            "download_speed": 512000,
            "files": [
                { "id": 3, "name": "Show.S01E01.mkv", "size": 500 },
                { "id": 4, "name": "subs.srt", "size": 1 }
            ]
        });
        let item = download_of(&entry, "torrent").unwrap();
        assert_eq!(item.id, "12");
        assert_eq!(item.status, "downloading");
        assert_eq!(item.progress, 42.0);
        assert_eq!(item.speed_bytes_sec, 512000);
        assert_eq!(item.files.len(), 1);
        assert_eq!(item.files[0].id, "3");
    }
}

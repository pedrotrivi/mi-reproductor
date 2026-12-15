//! Real-Debrid · REST 1.0 (`https://api.real-debrid.com/rest/1.0`).
//!
//! Flujo: `POST torrents/addMagnet` -> `GET torrents/info/{id}` (sondeo; si pide
//! selección de archivos, `POST torrents/selectFiles/{id}` con `files=all`) ->
//! `POST unrestrict/link` para cada enlace -> elegir el vídeo principal.
//!
//! Autenticación: cabecera `Authorization: Bearer <token privado>`.

use super::{
    base_name, client, display_name, pick_main, Account, Candidate, ResolvedStream, UnlockError,
    UnlockedLink,
};
use serde_json::Value;
use std::time::Duration;

const API: &str = "https://api.real-debrid.com/rest/1.0";
const POLL: Duration = Duration::from_secs(4);
const MAX_POLLS: usize = 75;
/// Un torrent normal tiene uno o dos vídeos; no hace falta desbloquear 50.
const MAX_LINKS: usize = 8;

pub struct Client {
    http: reqwest::Client,
    token: String,
}

impl Client {
    pub fn new(token: impl Into<String>) -> Result<Self, String> {
        let token = token.into().trim().to_string();
        if token.is_empty() {
            return Err("falta el token privado de Real-Debrid".into());
        }
        Ok(Self { http: client(30)?, token })
    }

    pub async fn resolve(
        &self,
        magnet: &str,
        notify: &mut (dyn FnMut(&str) + Send),
    ) -> Result<ResolvedStream, String> {
        let id = self.add_magnet(magnet).await?;
        notify("Real-Debrid aceptó el magnet; preparando los archivos…");

        let links = self.wait_ready(&id, notify).await?;
        if links.is_empty() {
            return Err("Real-Debrid no devolvió enlaces para este magnet".into());
        }

        let mut candidates: Vec<Candidate> = Vec::new();
        for link in links.iter().take(MAX_LINKS) {
            match self.unrestrict(link).await {
                Ok(candidate) => candidates.push(candidate),
                // Un enlace suelto puede fallar sin invalidar el resto.
                Err(err) => notify(&format!("No pude desbloquear un archivo: {err}")),
            }
        }

        let pick = pick_main(&candidates, None, None)
            .ok_or_else(|| "Real-Debrid no devolvió ningún enlace reproducible".to_string())?;
        notify(&format!("Desbloqueando {}…", display_name(pick)));
        Ok(ResolvedStream {
            url: pick.link.clone(),
            filename: display_name(pick).to_string(),
            size: pick.size,
        })
    }

    /// Desbloquea un enlace de hoster con `unrestrict/link`.
    pub async fn unlock_hoster(&self, link: &str) -> Result<UnlockedLink, UnlockError> {
        let link = link.trim();
        if !(link.starts_with("http://") || link.starts_with("https://")) {
            return Err(UnlockError::new("LINK_INVALID", "el enlace no es http(s)"));
        }

        let response = self
            .http
            .post(format!("{API}/unrestrict/link"))
            .bearer_auth(&self.token)
            .form(&[("link", link)])
            .send()
            .await
            .map_err(|err| UnlockError::new("NETWORK", err.to_string()))?;

        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        let value: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        if !status.is_success() {
            return Err(classify_error(status.as_u16(), &value, &body));
        }

        let url = value["download"]
            .as_str()
            .filter(|url| url.starts_with("http"))
            .map(str::to_string)
            .ok_or_else(|| {
                UnlockError::new("LINK_EMPTY", "Real-Debrid no devolvió un enlace directo")
            })?;
        let filename = value["filename"]
            .as_str()
            .map(|name| base_name(name))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| base_name(&url));

        Ok(UnlockedLink {
            url,
            filename,
            size: value["filesize"].as_u64().unwrap_or(0),
            host: value["host"].as_str().unwrap_or("").to_string(),
            streams: Vec::new(),
        })
    }

    pub async fn account(&self) -> Result<Account, String> {
        let value = self.get("/user").await?;
        let username = value["username"].as_str().unwrap_or("").to_string();
        if username.is_empty() {
            return Err("Real-Debrid no devolvió los datos de la cuenta".into());
        }
        let premium = value["type"].as_str() == Some("premium")
            || value["premium"].as_i64().unwrap_or(0) > 0;
        Ok(Account {
            username,
            email: value["email"].as_str().unwrap_or("").to_string(),
            plan: if premium { "Premium".into() } else { "Gratis".into() },
            premium,
            // `expiration` ya viene como ISO-8601 ("2032-06-06T04:42:42.000Z").
            expires_at: value["expiration"].as_str().map(str::to_string),
        })
    }

    async fn add_magnet(&self, magnet: &str) -> Result<String, String> {
        let response = self
            .http
            .post(format!("{API}/torrents/addMagnet"))
            .bearer_auth(&self.token)
            .form(&[("magnet", magnet)])
            .send()
            .await
            .map_err(|err| format!("no pude conectar con Real-Debrid: {err}"))?;

        let value = self.json(response).await?;
        value["id"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| "Real-Debrid no devolvió el id del torrent".to_string())
    }

    async fn wait_ready(
        &self,
        id: &str,
        notify: &mut (dyn FnMut(&str) + Send),
    ) -> Result<Vec<String>, String> {
        let mut selected = false;
        for attempt in 1..=MAX_POLLS {
            let info = self.get(&format!("/torrents/info/{id}")).await?;
            let status = info["status"].as_str().unwrap_or("");

            match status {
                "downloaded" => {
                    let links: Vec<String> = info["links"]
                        .as_array()
                        .map(|items| {
                            items.iter().filter_map(|item| item.as_str().map(str::to_string)).collect()
                        })
                        .unwrap_or_default();
                    if links.is_empty() {
                        return Err("Real-Debrid dice que está listo pero no hay enlaces".into());
                    }
                    return Ok(links);
                }
                // Real-Debrid exige elegir archivos antes de descargar.
                "waiting_files_selection" if !selected => {
                    notify("Seleccionando todos los archivos en Real-Debrid…");
                    self.select_all(id).await?;
                    selected = true;
                }
                "magnet_conversion" => notify(&format!(
                    "Real-Debrid convirtiendo el magnet… ({attempt}/{MAX_POLLS})"
                )),
                "queued" | "downloading" | "compressing" | "uploading" => {
                    let progress = info["progress"].as_f64().unwrap_or(0.0);
                    notify(&format!(
                        "Real-Debrid: {status} ({attempt}/{MAX_POLLS}) {progress:.0}%"
                    ));
                }
                "magnet_error" => return Err("Real-Debrid no pudo leer el magnet (magnet_error)".into()),
                "virus" => return Err("Real-Debrid marcó el torrent como virus".into()),
                "dead" => return Err("el torrent está muerto: no hay seeds disponibles".into()),
                "error" => return Err("Real-Debrid devolvió error al preparar el torrent".into()),
                other => notify(&format!("Real-Debrid: {other} ({attempt}/{MAX_POLLS})")),
            }

            tokio::time::sleep(POLL).await;
        }
        Err("el magnet sigue descargándose en Real-Debrid; reinténtalo en unos minutos".into())
    }

    async fn select_all(&self, id: &str) -> Result<(), String> {
        let response = self
            .http
            .post(format!("{API}/torrents/selectFiles/{id}"))
            .bearer_auth(&self.token)
            .form(&[("files", "all")])
            .send()
            .await
            .map_err(|err| format!("no pude seleccionar los archivos: {err}"))?;

        // 202 = la acción ya estaba hecha; también es un éxito para nosotros.
        if response.status() == reqwest::StatusCode::ACCEPTED {
            return Ok(());
        }
        self.json(response).await.map(|_| ())
    }

    async fn unrestrict(&self, link: &str) -> Result<Candidate, String> {
        let response = self
            .http
            .post(format!("{API}/unrestrict/link"))
            .bearer_auth(&self.token)
            .form(&[("link", link)])
            .send()
            .await
            .map_err(|err| format!("no pude desbloquear el enlace: {err}"))?;

        let value = self.json(response).await?;
        let url = value["download"]
            .as_str()
            .ok_or_else(|| "Real-Debrid no devolvió el enlace final".to_string())?
            .to_string();
        let name = value["filename"]
            .as_str()
            .map(|name| base_name(name))
            .unwrap_or_default();
        Ok(Candidate {
            link: url,
            size: value["filesize"].as_u64().unwrap_or(0),
            name,
        })
    }

    async fn get(&self, path: &str) -> Result<Value, String> {
        let response = self
            .http
            .get(format!("{API}{path}"))
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(|err| format!("no pude conectar con Real-Debrid: {err}"))?;
        self.json(response).await
    }

    /// Real-Debrid responde 4xx con `{"error": "...", "error_code": N}`.
    async fn json(&self, response: reqwest::Response) -> Result<Value, String> {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        let value: Value = serde_json::from_str(&body).unwrap_or(Value::Null);

        if status.is_success() {
            return Ok(value);
        }

        let detail = value["error"]
            .as_str()
            .map(str::to_string)
            .or_else(|| value["error_code"].as_str().map(str::to_string))
            .unwrap_or_else(|| body.chars().take(120).collect());

        Err(match status.as_u16() {
            401 => "Real-Debrid rechazó el token (401): revísalo en Ajustes → Servicios".to_string(),
            403 => format!("Real-Debrid denegó el acceso (403): {detail}"),
            429 => "Real-Debrid limitó las peticiones (429): espera unos segundos".to_string(),
            503 => format!("Real-Debrid no está disponible (503): {detail}"),
            code => format!("Real-Debrid respondió {code}: {detail}"),
        })
    }
}

/// Traduce un error de Real-Debrid y marca los hosters no soportados para que
/// la fachada pueda probar con el siguiente proveedor conectado.
fn classify_error(status: u16, value: &Value, body: &str) -> UnlockError {
    let detail = value["error"]
        .as_str()
        .map(str::to_string)
        .or_else(|| value["error_code"].as_str().map(str::to_string))
        .unwrap_or_else(|| body.chars().take(140).collect::<String>());
    let lower = detail.to_ascii_lowercase();
    let unsupported = value["error_code"].as_i64() == Some(19)
        || lower.contains("unsupported")
        || lower.contains("not supported")
        || lower.contains("hoster_not")
        || lower.contains("invalid hoster");
    if unsupported {
        return UnlockError::new("HOSTER_UNSUPPORTED", detail);
    }
    match status {
        401 | 403 => UnlockError::new(
            "AUTH",
            "Real-Debrid rechazó el token: revísalo en Ajustes → Servicios",
        ),
        429 => UnlockError::new("SLOW_DOWN", "Real-Debrid limitó las peticiones: espera unos segundos"),
        _ => UnlockError::new("HTTP_ERROR", format!("Real-Debrid respondió {status}: {detail}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn distingue_hoster_no_soportado_de_error_real() {
        let unsupported = classify_error(
            400,
            &json!({ "error": "hoster unsupported", "error_code": 19 }),
            "",
        );
        assert!(unsupported.unsupported(), "{}", unsupported);

        let auth = classify_error(401, &json!({ "error": "bad token" }), "");
        assert!(!auth.unsupported());
        assert_eq!(auth.code, "AUTH");

        let rate = classify_error(429, &json!({ "error": "slow down" }), "");
        assert_eq!(rate.code, "SLOW_DOWN");

        // El código 19 sin mensaje también cuenta como no soportado.
        assert!(classify_error(400, &json!({ "error_code": 19 }), "").unsupported());
    }

    fn links_of(info: &Value) -> Vec<String> {
        info["links"]
            .as_array()
            .map(|items| items.iter().filter_map(|item| item.as_str().map(str::to_string)).collect())
            .unwrap_or_default()
    }

    #[test]
    fn extrae_los_enlaces_cuando_esta_descargado() {
        let info = json!({
            "status": "downloaded",
            "links": ["https://real-debrid.com/d/AAA", "https://real-debrid.com/d/BBB"]
        });
        assert_eq!(links_of(&info).len(), 2);
        assert_eq!(links_of(&json!({ "status": "downloaded" })).len(), 0);
    }

    #[test]
    fn un_token_vacio_es_un_error_claro() {
        let err = Client::new("   ").err().expect("debe fallar");
        assert!(err.contains("Real-Debrid"));
    }
}

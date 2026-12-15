use hmac::{Hmac, Mac};
use reqwest::header::{ACCEPT, ACCEPT_LANGUAGE, HeaderMap, HeaderValue, USER_AGENT};
use serde::Deserialize;
use sha2::Sha256;
use std::time::{SystemTime, UNIX_EPOCH};

type HmacSha256 = Hmac<Sha256>;

const DEFAULT_RESOLVER: &str = "https://nebula.dns.army";
const NEBULA_SCHEME: &str = "nebula://";

#[derive(Debug, Clone)]
pub struct ResolverConfig {
    pub base_url: String,
    pub app_secret: String,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolveResult {
    pub url: String,
    pub filename: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ResolvePayload {
    url: Option<String>,
    filename: Option<String>,
    error: Option<String>,
    status: Option<String>,
}

pub fn is_nebula_ref(url: &str) -> bool {
    url.trim().starts_with(NEBULA_SCHEME)
}

pub fn public_id_from_ref(url: &str) -> Option<String> {
    let trimmed = url.trim();
    if !trimmed.starts_with(NEBULA_SCHEME) {
        return None;
    }
    let id = trimmed[NEBULA_SCHEME.len()..].trim_matches('/');
    if id.is_empty() {
        return None;
    }
    Some(id.to_string())
}

pub fn read_resolver_from_sync(sync_json_path: &str) -> Result<ResolverConfig, String> {
    let text = std::fs::read_to_string(sync_json_path)
        .map_err(|err| format!("no pude leer sync.json: {err}"))?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|err| format!("sync.json no es JSON válido: {err}"))?;
    let base = value
        .get("r")
        .and_then(|v| v.as_str())
        .unwrap_or(DEFAULT_RESOLVER)
        .trim()
        .trim_end_matches('/')
        .to_string();
    let secret = value
        .get("rs")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    Ok(ResolverConfig {
        base_url: if base.is_empty() {
            DEFAULT_RESOLVER.to_string()
        } else {
            base
        },
        app_secret: secret,
    })
}

fn signature_headers(secret: &str, public_id: &str) -> Result<(String, String), String> {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|err| format!("reloj del sistema: {err}"))?
        .as_secs()
        .to_string();
    let msg = format!("{ts}:{public_id}");
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
        .map_err(|_| "secreto HMAC inválido".to_string())?;
    mac.update(msg.as_bytes());
    let sig = hex::encode(mac.finalize().into_bytes());
    Ok((ts, sig))
}

pub async fn resolve_public_link(
    public_id: &str,
    config: &ResolverConfig,
    resolver_override: &str,
) -> Result<ResolveResult, String> {
    let pid = public_id.trim();
    if pid.is_empty() {
        return Err("identificador Nebula vacío".into());
    }

    let base = {
        let override_url = resolver_override.trim().trim_end_matches('/');
        if override_url.is_empty() {
            config.base_url.trim_end_matches('/').to_string()
        } else {
            override_url.to_string()
        }
    };
    let endpoint = format!("{base}/api/v1/public/resolve/{pid}");

    // El servidor rechaza salidas por proxy («Conexiones desde proxy no permitidas»).
    // Reqwest usaría el proxy de Windows; esta llamada tiene que ir directa.
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .no_proxy()
        .build()
        .map_err(|err| format!("cliente HTTP: {err}"))?;

    let mut headers = HeaderMap::new();
    headers.insert(
        USER_AGENT,
        HeaderValue::from_static("NebulaKodiAddon/0.1.4 (Windows)"),
    );
    headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
    headers.insert(
        ACCEPT_LANGUAGE,
        HeaderValue::from_static("es-ES"),
    );
    headers.insert("X-Nebula-Client", HeaderValue::from_static("kodi"));
    headers.insert("X-Nebula-Version", HeaderValue::from_static("0.1.4"));
    if !config.app_secret.is_empty() {
        let (ts, sig) = signature_headers(&config.app_secret, pid)?;
        headers.insert("X-Nebula-Ts", HeaderValue::from_str(&ts).map_err(|e| e.to_string())?);
        headers.insert("X-Nebula-Sig", HeaderValue::from_str(&sig).map_err(|e| e.to_string())?);
    }

    let resp = client
        .get(&endpoint)
        .headers(headers)
        .send()
        .await
        .map_err(|err| format!("no pude conectar con Nebula ({base}): {err}"))?;

    let status = resp.status();
    let body: ResolvePayload = resp
        .json()
        .await
        .unwrap_or(ResolvePayload {
            url: None,
            filename: None,
            error: Some("respuesta no JSON".into()),
            status: None,
        });

    if status.is_success() {
        let url = body.url.unwrap_or_default().trim().to_string();
        if url.is_empty() {
            return Err("el servidor no devolvió URL".into());
        }
        let filename = body
            .filename
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        return Ok(ResolveResult { url, filename });
    }

    let srv = body
        .error
        .or(body.status)
        .unwrap_or_else(|| format!("HTTP {}", status.as_u16()));
    if status.as_u16() == 404 {
        return Err(format!("enlace no disponible (actualiza el catálogo): {srv}"));
    }
  if status.as_u16() == 429 {
        return Err(format!("límite de desbloqueos: {srv}"));
    }
    Err(format!("Nebula respondió {status}: {srv}"))
}

pub async fn resolve_nebula_uri(
    uri: &str,
    sync_json_path: &str,
    resolver_override: &str,
) -> Result<ResolveResult, String> {
    let public_id = public_id_from_ref(uri).ok_or_else(|| "no es una referencia nebula://".to_string())?;
    let config = read_resolver_from_sync(sync_json_path)?;
    resolve_public_link(&public_id, &config, resolver_override).await
}
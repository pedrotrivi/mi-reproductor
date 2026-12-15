//! Carga del catálogo JSON: remoto (http/https) o local (ruta del sistema).
//!
//! Pasa por Rust para no tener que relajar la CSP del webview: el usuario puede
//! apuntar a cualquier host sin abrir `connect-src` a todo Internet.
//!
//! Los catálogos privados (por ejemplo un PostgREST de Supabase) necesitan dos
//! cabeceras: `apikey` y `Authorization: Bearer …`. Ambos valores los inyecta
//! Rust desde el Credential Manager; el webview solo ve el perfil, nunca la clave.

use std::time::Duration;

/// Un catálogo con muchas entradas no debería pasar de aquí.
const MAX_BYTES: usize = 32 * 1024 * 1024;
/// PostgREST de Supabase recorta en 1000 filas salvo configuración manual.
const PAGE_SIZE: usize = 1000;
/// Tope de seguridad para la paginación (100 000 títulos).
const MAX_PAGES: usize = 100;

/// Credenciales opcionales de un catálogo privado.
#[derive(Debug, Clone, Default)]
pub struct Credentials {
    /// Cabecera `apikey`: la `anon key` del proyecto de Supabase.
    pub apikey: Option<String>,
    /// Cabecera `Authorization: Bearer …`: JWT del catálogo.
    pub token: Option<String>,
}

impl Credentials {
    /// Un valor en blanco cuenta como ausente: no añade cabeceras.
    pub fn is_public(&self) -> bool {
        clean(self.apikey.as_deref()).is_none() && clean(self.token.as_deref()).is_none()
    }
}

pub async fn load(source: &str, cache_dir: Option<&std::path::Path>) -> Result<String, String> {
    load_with(source, &Credentials::default(), cache_dir).await
}

pub async fn load_with(
    source: &str,
    credentials: &Credentials,
    cache_dir: Option<&std::path::Path>,
) -> Result<String, String> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return Err("indica una URL o una ruta de archivo".into());
    }

    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return download(trimmed, credentials, cache_dir).await;
    }

    read_local(trimmed)
}

/// Cabeceras de autenticación, sin valores vacíos ni espacios sobrantes.
fn auth_headers(credentials: &Credentials) -> Vec<(&'static str, String)> {
    let mut headers = Vec::new();
    if let Some(key) = clean(credentials.apikey.as_deref()) {
        headers.push(("apikey", key));
    }
    if let Some(token) = clean(credentials.token.as_deref()) {
        headers.push(("authorization", format!("Bearer {token}")));
    }
    headers
}

fn clean(value: Option<&str>) -> Option<String> {
    value.map(str::trim).filter(|text| !text.is_empty()).map(str::to_string)
}

/// ¿La URL es un endpoint de PostgREST (tabla o vista de Supabase)?
///
/// Solo en ese caso se pagina con `limit`/`offset`: en un servidor de ficheros
/// esos parámetros se ignorarían y el catálogo se descargaría una sola vez.
fn is_postgrest(url: &str) -> bool {
    url.contains("/rest/v1/") && !url.contains("/rest/v1/rpc/")
}

/// Añade `limit`/`offset` respetando una query previa.
fn page_url(base: &str, offset: usize) -> String {
    let separator = if base.contains('?') { '&' } else { '?' };
    format!("{base}{separator}limit={PAGE_SIZE}&offset={offset}")
}

async fn download(
    url: &str,
    credentials: &Credentials,
    cache_dir: Option<&std::path::Path>,
) -> Result<String, String> {
    if !is_postgrest(url) {
        return download_page(url, credentials, cache_dir).await;
    }

    let mut rows: Vec<serde_json::Value> = Vec::new();
    let mut bytes = 0usize;

    for page in 0..MAX_PAGES {
        let body = download_page(&page_url(url, page * PAGE_SIZE), credentials, cache_dir).await?;
        bytes += body.len();
        if bytes > MAX_BYTES {
            return Err("el catálogo es demasiado grande".into());
        }

        let value: serde_json::Value = match serde_json::from_str(&body) {
            Ok(value) => value,
            // Un objeto suelto (error ya filtrado por el status) se devuelve tal cual.
            Err(_) => return Ok(body),
        };
        let count = match value.as_array() {
            Some(items) => items.len(),
            None => return Ok(body),
        };
        if let Some(items) = value.as_array() {
            rows.extend(items.iter().cloned());
        }
        if count < PAGE_SIZE {
            break;
        }
    }

    serde_json::to_string(&serde_json::Value::Array(rows))
        .map_err(|err| format!("no pude unir las páginas del catálogo: {err}"))
}

async fn download_page(
    url: &str,
    credentials: &Credentials,
    cache_dir: Option<&std::path::Path>,
) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .user_agent("TRVideos/0.1")
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|err| format!("no pude crear el cliente HTTP: {err}"))?;

    let key = cache_key(url, credentials);
    let cached = cache_dir.and_then(|dir| read_cached(dir, &key));

    let mut request = client.get(url).header("accept", "application/json");
    for (name, value) in auth_headers(credentials) {
        request = request.header(name, value);
    }
    if let Some(hit) = &cached {
        for (name, value) in conditional_headers(&hit.meta) {
            request = request.header(name, value);
        }
    }

    let response = request
        .send()
        .await
        .map_err(|err| format!("no pude descargar el catálogo: {err}"))?;

    let status = response.status();
    if status.as_u16() == 304 {
        if let Some(hit) = cached {
            return Ok(hit.body);
        }
        return Err("el catálogo no ha cambiado, pero no hay copia local".into());
    }

    let etag = header_value(response.headers(), "etag");
    let last_modified = header_value(response.headers(), "last-modified");
    // Un catálogo normal no llega a 32 MB: si el servidor lo anuncia, ni lo bajamos.
    if let Some(length) = response.content_length() {
        if length as usize > MAX_BYTES {
            return Err("el catálogo es demasiado grande".into());
        }
    }

    let bytes = response
        .bytes()
        .await
        .map_err(|err| format!("no pude leer el catálogo: {err}"))?;

    if !status.is_success() {
        return Err(http_error(status.as_u16(), &bytes));
    }
    if bytes.len() > MAX_BYTES {
        return Err("el catálogo es demasiado grande".into());
    }

    let body = String::from_utf8(bytes.to_vec()).map_err(|_| "el catálogo no es UTF-8 válido".to_string())?;
    if let Some(dir) = cache_dir {
        let _ = store_cached(dir, &key, &body, etag, last_modified);
    }
    Ok(body)
}

fn header_value(headers: &reqwest::header::HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct CatalogCacheMeta {
    #[serde(default)]
    etag: Option<String>,
    #[serde(default)]
    last_modified: Option<String>,
    hash: String,
}

struct CachedCatalog {
    body: String,
    meta: CatalogCacheMeta,
}

/// Cabeceras condicionales. Con ETag o Last-Modified el servidor puede responder 304.
fn conditional_headers(meta: &CatalogCacheMeta) -> Vec<(&'static str, String)> {
    let mut headers = Vec::new();
    if let Some(etag) = meta.etag.as_deref().map(str::trim).filter(|value| !value.is_empty()) {
        headers.push(("if-none-match", etag.to_string()));
    }
    if let Some(modified) = meta
        .last_modified
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        headers.push(("if-modified-since", modified.to_string()));
    }
    headers
}

fn cache_key(url: &str, credentials: &Credentials) -> String {
    let mut raw = url.trim().to_string();
    raw.push('\n');
    if let Some(key) = clean(credentials.apikey.as_deref()) {
        raw.push_str(&fnv_hex(key.as_bytes()));
    }
    raw.push('\n');
    if let Some(token) = clean(credentials.token.as_deref()) {
        raw.push_str(&fnv_hex(token.as_bytes()));
    }
    fnv_hex(raw.as_bytes())
}

fn fnv_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn read_cached(dir: &std::path::Path, key: &str) -> Option<CachedCatalog> {
    let body = std::fs::read_to_string(dir.join(format!("{key}.body"))).ok()?;
    let meta_text = std::fs::read_to_string(dir.join(format!("{key}.meta"))).ok()?;
    let meta = serde_json::from_str::<CatalogCacheMeta>(&meta_text).ok()?;
    if meta.hash != fnv_hex(body.as_bytes()) {
        return None;
    }
    Some(CachedCatalog { body, meta })
}

fn store_cached(
    dir: &std::path::Path,
    key: &str,
    body: &str,
    etag: Option<String>,
    last_modified: Option<String>,
) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|err| format!("no pude crear la caché del catálogo: {err}"))?;
    let meta = CatalogCacheMeta {
        etag,
        last_modified,
        hash: fnv_hex(body.as_bytes()),
    };
    let meta_json = serde_json::to_string(&meta).map_err(|err| err.to_string())?;
    std::fs::write(dir.join(format!("{key}.body")), body)
        .map_err(|err| format!("no pude guardar el catálogo: {err}"))?;
    std::fs::write(dir.join(format!("{key}.meta")), meta_json)
        .map_err(|err| format!("no pude guardar la versión del catálogo: {err}"))?;
    Ok(())
}

/// Mensaje útil para un fallo HTTP: PostgREST explica el motivo en `message`.
fn http_error(status: u16, body: &[u8]) -> String {
    let detail = serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|value| {
            value
                .get("message")
                .and_then(|message| message.as_str())
                .map(str::to_string)
        });

    match (status, detail) {
        (401 | 403, Some(message)) => {
            format!("el catálogo rechazó las credenciales ({status}): {message}")
        }
        (401 | 403, None) => format!(
            "el catálogo rechazó las credenciales ({status}); revisa la API key y el token"
        ),
        (_, Some(message)) => format!("el servidor respondió {status}: {message}"),
        (_, None) => format!("el servidor respondió {status}"),
    }
}

fn read_local(source: &str) -> Result<String, String> {
    let mut path = source.strip_prefix("file://").unwrap_or(source).to_string();
    if cfg!(windows) {
        // file:///C:/ruta -> C:\ruta
        path = path.trim_start_matches('/').replace('/', "\\");
    }

    let meta = std::fs::metadata(&path).map_err(|err| format!("no encuentro «{path}»: {err}"))?;
    if meta.len() as usize > MAX_BYTES {
        return Err("el catálogo es demasiado grande".into());
    }

    std::fs::read_to_string(&path).map_err(|err| format!("no pude leer «{path}»: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn las_credenciales_vacias_no_mandan_cabeceras() {
        assert!(auth_headers(&Credentials::default()).is_empty());
        let blank = Credentials { apikey: Some("   ".into()), token: Some("".into()) };
        assert!(blank.is_public());
        assert!(auth_headers(&blank).is_empty());
    }

    #[test]
    fn añade_apikey_y_bearer_sin_espacios() {
        let credentials = Credentials {
            apikey: Some(" anon-key \n".into()),
            token: Some(" jwt.value ".into()),
        };
        assert!(!credentials.is_public());
        let headers = auth_headers(&credentials);
        assert_eq!(headers[0], ("apikey", "anon-key".to_string()));
        assert_eq!(headers[1], ("authorization", "Bearer jwt.value".to_string()));
    }

    #[test]
    fn explica_los_fallos_de_autenticacion() {
        let body = br#"{"code":"PGRST301","message":"JWT expired"}"#;
        let error = http_error(401, body);
        assert!(error.contains("rechazó las credenciales"), "{error}");
        assert!(error.contains("JWT expired"), "{error}");

        let plain = http_error(403, b"");
        assert!(plain.contains("revisa la API key y el token"), "{plain}");
    }

    #[test]
    fn los_errores_del_servidor_incluyen_su_mensaje() {
        let body = br#"{"message":"relation does not exist"}"#;
        assert_eq!(
            http_error(404, body),
            "el servidor respondió 404: relation does not exist"
        );
        assert_eq!(http_error(500, b"sin json"), "el servidor respondió 500");
    }

    #[test]
    fn solo_pagina_endpoints_de_postgrest() {
        assert!(is_postgrest(
            "https://abc.supabase.co/rest/v1/catalog_entries_json"
        ));
        // RPC: limit/offset serían argumentos de la función, no paginación.
        assert!(!is_postgrest("https://abc.supabase.co/rest/v1/rpc/catalogo"));
        assert!(!is_postgrest("https://host/catalogo.json"));
        assert!(!is_postgrest(r"C:\catalogo.json"));
    }

    #[test]
    fn la_condicion_usa_etag_y_last_modified() {
        let meta = CatalogCacheMeta {
            etag: Some(" \"v3\" ".into()),
            last_modified: Some("Tue, 01 Dec 2026 12:00:00 GMT".into()),
            hash: "abc".into(),
        };
        let headers = conditional_headers(&meta);
        assert_eq!(headers[0], ("if-none-match", "\"v3\"".to_string()));
        assert_eq!(headers[1].0, "if-modified-since");
        let empty = CatalogCacheMeta { etag: Some("  ".into()), last_modified: None, hash: "abc".into() };
        assert!(conditional_headers(&empty).is_empty());
    }

    #[test]
    fn la_cache_no_relee_un_cuerpo_distinto_al_hash() {
        let dir = std::env::temp_dir().join(format!("trvl-catalog-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        store_cached(&dir, "abc", "{\"entries\":[]}", Some("\"v1\"".into()), None).unwrap();
        let hit = read_cached(&dir, "abc").unwrap();
        assert_eq!(hit.body, "{\"entries\":[]}");
        assert_eq!(hit.meta.etag.as_deref(), Some("\"v1\""));
        std::fs::write(dir.join("abc.body"), "{\"entries\":[1]}").unwrap();
        assert!(read_cached(&dir, "abc").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn la_clave_cambia_si_cambia_la_credencial_no_el_texto() {
        let public = cache_key("https://host/catalog.json", &Credentials::default());
        let private = cache_key(
            "https://host/catalog.json",
            &Credentials { apikey: Some("secreta".into()), token: None },
        );
        assert_ne!(public, private);
        assert_eq!(public, cache_key("https://host/catalog.json", &Credentials::default()));
        assert!(!public.contains("secreta"));
        assert!(!private.contains("secreta"));
    }

    #[test]
    fn construye_la_url_de_cada_pagina() {
        assert_eq!(
            page_url("https://h/rest/v1/v", 0),
            "https://h/rest/v1/v?limit=1000&offset=0"
        );
        assert_eq!(
            page_url("https://h/rest/v1/v?select=tmdbId", 1000),
            "https://h/rest/v1/v?select=tmdbId&limit=1000&offset=1000"
        );
    }
}

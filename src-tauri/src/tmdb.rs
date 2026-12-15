//! Consultas a TMDB desde Rust para que la API key no viva en el webview.
//!
//! Acepta tanto el token v4 (`eyJ…`, va en la cabecera `Authorization`) como la
//! key v3 de 32 caracteres (va en la query). Si el usuario distribuye el
//! instalador, cada PC usa su propia key desde Ajustes.

use reqwest::Client;
use std::time::Duration;

const API: &str = "https://api.themoviedb.org/3";
const LANGUAGE: &str = "es-ES";
const AGENT: &str = "TRVideos/0.1";

pub fn is_token(key: &str) -> bool {
    key.starts_with("eyJ")
}

/// Solo rutas de la API de TMDB: evita que el webview pida cualquier host.
fn valid_path(path: &str) -> bool {
    !path.is_empty()
        && path.starts_with('/')
        && path.len() <= 200
        && path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-'))
}

fn client() -> Result<Client, String> {
    Client::builder()
        .user_agent(AGENT)
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|err| format!("no pude crear el cliente HTTP: {err}"))
}

pub async fn request(
    path: &str,
    params: &[(String, String)],
    key: &str,
) -> Result<serde_json::Value, String> {
    if !valid_path(path) {
        return Err("ruta de TMDB no permitida".into());
    }
    if key.trim().is_empty() {
        return Err("TMDB no está configurado: añade tu key en Ajustes → Servicios".into());
    }

    let mut query: Vec<(String, String)> = vec![
        ("language".into(), LANGUAGE.into()),
        ("include_adult".into(), "false".into()),
    ];
    query.extend(params.iter().cloned());

    let mut req = client()?.get(format!("{API}{path}"));
    if is_token(key) {
        req = req.bearer_auth(key.trim());
    } else {
        query.push(("api_key".into(), key.trim().to_string()));
    }

    let response = req
        .query(&query)
        .send()
        .await
        .map_err(|err| format!("no pude conectar con TMDB: {err}"))?;

    let status = response.status();
    if status == reqwest::StatusCode::UNAUTHORIZED {
        return Err("TMDB rechazó la key (401): revísala en Ajustes → Servicios".into());
    }
    if !status.is_success() {
        return Err(format!("TMDB respondió {}", status.as_u16()));
    }

    response
        .json::<serde_json::Value>()
        .await
        .map_err(|err| format!("respuesta ilegible de TMDB: {err}"))
}

/// Comprueba la key con el endpoint más barato que exige autenticación.
pub async fn check(key: &str) -> Result<serde_json::Value, String> {
    let value = request("/configuration", &[], key).await?;
    Ok(serde_json::json!({
        "ok": value.get("images").is_some(),
        "detail": "TMDB responde correctamente",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acepta_rutas_de_la_api_y_rechaza_urls_completas() {
        assert!(valid_path("/movie/popular"));
        assert!(valid_path("/discover/movie"));
        assert!(!valid_path("https://evil.test/steal"));
        assert!(!valid_path("/movie/popular?api_key=x"));
        assert!(!valid_path(""));
    }

    #[test]
    fn distingue_token_v4_de_key_v3() {
        assert!(is_token("eyJhbGciOiJIUzI1NiJ9.abc"));
        assert!(!is_token("b6b1a7c1a3b645e64be4f0eac9437dc1"));
    }
}

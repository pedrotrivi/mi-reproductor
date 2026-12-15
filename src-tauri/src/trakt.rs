//! Scrobble y “seguir viendo” de Trakt.
//!
//! El client id (público) vive en ajustes. El access token es el secreto `trakt`
//! y no sale del almacén. Si no hay cuenta, las llamadas no hacen nada.

use serde::Serialize;
use serde_json::{json, Value};

const API: &str = "https://api.trakt.tv";
pub const TOKEN: &str = "trakt";

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackRow {
    pub tmdb_id: u32,
    pub kind: String,
    pub title: String,
    pub year: String,
    /// 0..1
    pub progress: f64,
    pub paused_at: String,
    pub season: Option<u32>,
    pub episode: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScrobbleInput {
    pub action: String,
    pub tmdb_id: u32,
    pub kind: String,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    /// Porcentaje 0..100, como lo pide Trakt.
    pub progress: f64,
}

use serde::Deserialize;

pub async fn playback(client_id: &str, token: &str) -> Result<Vec<PlaybackRow>, String> {
    let body = request(client_id, token, "GET", "/sync/playback", None).await?;
    parse_playback(&body)
}

pub async fn scrobble(client_id: &str, token: &str, item: &ScrobbleInput) -> Result<(), String> {
    let action = match item.action.trim() {
        "start" | "pause" | "stop" => item.action.trim(),
        _ => return Err("acción de Trakt desconocida".into()),
    };
    let progress = item.progress.clamp(0.0, 100.0);
    let body = if item.kind == "tv" {
        let season = item.season.unwrap_or(0);
        let episode = item.episode.unwrap_or(0);
        if season == 0 || episode == 0 {
            return Ok(());
        }
        json!({
            "progress": progress,
            "show": { "ids": { "tmdb": item.tmdb_id } },
            "episode": { "season": season, "number": episode }
        })
    } else {
        json!({
            "progress": progress,
            "movie": { "ids": { "tmdb": item.tmdb_id } }
        })
    };
    let _ = request(client_id, token, "POST", &format!("/scrobble/{action}"), Some(body)).await?;
    Ok(())
}

async fn request(
    client_id: &str,
    token: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(8))
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|err| format!("no pude crear el cliente de Trakt: {err}"))?;
    let url = format!("{API}{path}");
    let mut call = match method {
        "POST" => client.post(url),
        _ => client.get(url),
    };
    call = call
        .header("Content-Type", "application/json")
        .header("trakt-api-version", "2")
        .header("trakt-api-key", client_id.trim())
        .header("Authorization", format!("Bearer {}", token.trim()));
    if let Some(body) = body {
        call = call.json(&body);
    }
    let response = call
        .send()
        .await
        .map_err(|err| format!("no pude conectar con Trakt: {err}"))?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if status.as_u16() == 401 {
        return Err("Trakt rechazó el token: vuelve a pegarlo en Ajustes".into());
    }
    if !status.is_success() {
        let detail = text.chars().take(180).collect::<String>();
        return Err(format!("Trakt respondió {}: {detail}", status.as_u16()));
    }
    Ok(text)
}

pub fn parse_playback(body: &str) -> Result<Vec<PlaybackRow>, String> {
    let value: Value = serde_json::from_str(body).map_err(|err| format!("Trakt devolvió JSON ilegible: {err}"))?;
    let Some(list) = value.as_array() else {
        return Ok(Vec::new());
    };
    let mut rows = Vec::new();
    for item in list {
        if let Some(row) = row_of(item) {
            rows.push(row);
        }
    }
    Ok(rows)
}

fn row_of(item: &Value) -> Option<PlaybackRow> {
    let progress = item.get("progress")?.as_f64()? / 100.0;
    let paused_at = item.get("paused_at").and_then(Value::as_str).unwrap_or("").to_string();
    let kind = item.get("type").and_then(Value::as_str).unwrap_or("");
    if kind == "movie" {
        let movie = item.get("movie")?;
        let tmdb_id = id_of(movie.get("ids")?)?;
        return Some(PlaybackRow {
            tmdb_id,
            kind: "movie".into(),
            title: text(movie, "title"),
            year: year_of(movie),
            progress: progress.clamp(0.0, 1.0),
            paused_at,
            season: None,
            episode: None,
        });
    }
    if kind == "episode" {
        let show = item.get("show")?;
        let episode = item.get("episode")?;
        let tmdb_id = id_of(show.get("ids")?)?;
        return Some(PlaybackRow {
            tmdb_id,
            kind: "tv".into(),
            title: text(show, "title"),
            year: year_of(show),
            progress: progress.clamp(0.0, 1.0),
            paused_at,
            season: episode.get("season").and_then(Value::as_u64).map(|n| n as u32),
            episode: episode.get("number").and_then(Value::as_u64).map(|n| n as u32),
        });
    }
    None
}

fn id_of(ids: &Value) -> Option<u32> {
    ids.get("tmdb").and_then(Value::as_u64).map(|n| n as u32).filter(|id| *id > 0)
}

fn text(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or("").trim().to_string()
}

fn year_of(value: &Value) -> String {
    value
        .get("year")
        .and_then(Value::as_u64)
        .filter(|year| *year > 0)
        .map(|year| year.to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_pelicula_y_episodio() {
        let raw = r#"[
          {"type":"movie","progress":50.0,"paused_at":"2020-01-01T00:00:00.000Z",
           "movie":{"title":"Dune","year":2021,"ids":{"tmdb":693134}}},
          {"type":"episode","progress":10.0,"paused_at":"2020-01-02T00:00:00.000Z",
           "show":{"title":"Dark","year":2017,"ids":{"tmdb":70523}},
           "episode":{"season":1,"number":2,"title":"Mentiras","ids":{"tmdb":1}}},
          {"type":"movie","progress":1,"movie":{"title":"Sin id","ids":{}}}
        ]"#;
        let rows = parse_playback(raw).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].tmdb_id, 693134);
        assert_eq!(rows[0].kind, "movie");
        assert!((rows[0].progress - 0.5).abs() < 0.001);
        assert_eq!(rows[0].year, "2021");
        assert_eq!(rows[1].tmdb_id, 70523);
        assert_eq!(rows[1].season, Some(1));
        assert_eq!(rows[1].episode, Some(2));
        assert_eq!(rows[1].title, "Dark");
    }
}

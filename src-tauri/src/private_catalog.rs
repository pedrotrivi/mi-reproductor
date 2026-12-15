//! Alta de una fuente verificada en el catálogo privado.
//!
//! El catálogo privado de la app es la biblioteca `imports` (el mismo JSON que
//! rellena la importación de carpetas y que se ve en Ajustes → Catálogo):
//!
//! ```json
//! [{ "tmdbId": 693134, "mediaType": "movie", "title": "Dune: Parte Dos",
//!    "url": "…", "importedAt": 0, "sources": [ { "label": "…", "quality": "2160p",
//!    "hdr": "HDR10", "audio": "Castellano 5.1", "size": "18.7 GB", "uri": "https://…" } ] }]
//! ```
//!
//! Aquí se inserta o actualiza esa entrada sin duplicar releases: se descarta
//! una fuente si ya está el mismo `infoHash`/`uri` o si ya hay otra de la misma
//! calidad para el mismo episodio. Los campos que no conoce el catálogo (año,
//! carátulas, sinopsis, IMDb…) se guardan igual junto a la entrada, para que el
//! JSON privado lleve todos los metadatos TMDB.

use crate::library;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::AppHandle;

/// Clave de la biblioteca donde vive el catálogo privado.
const LIBRARY_KEY: &str = "imports";
/// Marca de origen de las fuentes dadas de alta desde la ficha o la nube.
const VERIFIED_URL: &str = "debrid://verificado";

/// Entrada tal como la manda el webview: metadatos TMDB + una fuente.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryInput {
    pub tmdb_id: u64,
    #[serde(default)]
    pub media_type: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub year: String,
    #[serde(default)]
    pub poster: Option<String>,
    #[serde(default)]
    pub backdrop: Option<String>,
    #[serde(default)]
    pub overview: Option<String>,
    #[serde(default)]
    pub rating: Option<f64>,
    #[serde(default)]
    pub imdb_id: Option<String>,
    pub source: SourceInput,
}

/// Una fuente del catálogo (`CatalogSource` en el frontend).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceInput {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub quality: String,
    #[serde(default)]
    pub hdr: String,
    #[serde(default)]
    pub audio: String,
    #[serde(default)]
    pub audio_codec: Option<String>,
    #[serde(default)]
    pub size: String,
    pub uri: String,
    #[serde(default)]
    pub season: Option<u32>,
    #[serde(default)]
    pub episode: Option<u32>,
    /// Hash del torrent: evita duplicar el mismo release con otro enlace.
    #[serde(default)]
    pub info_hash: Option<String>,
}

/// Lo que se devuelve al webview: si entró y la lista completa resultante.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddOutcome {
    pub added: bool,
    pub message: String,
    /// Catálogo completo ya actualizado (el webview reemplaza su estado).
    pub entries: Value,
}

/// Inserta la fuente en `library/imports.json` y devuelve el catálogo completo.
pub fn add(app: &AppHandle, input: &EntryInput) -> Result<AddOutcome, String> {
    if input.tmdb_id == 0 {
        return Err("hace falta el TMDB ID para añadir la fuente al catálogo".into());
    }
    if input.source.uri.trim().is_empty() {
        return Err("la fuente no tiene un enlace reproducible".into());
    }

    let mut entries = load_entries(app)?;
    let added = merge(&mut entries, input)?;
    if added {
        let json = serde_json::to_string(&Value::Array(entries.clone()))
            .map_err(|err| format!("no pude preparar el catálogo: {err}"))?;
        library::save(app, LIBRARY_KEY, &json)?;
    }

    let message = if added {
        added_message(input)
    } else {
        format!(
            "«{}» ya estaba en tu catálogo con esa calidad o ese mismo enlace",
            display_title(input)
        )
    };
    Ok(AddOutcome { added, message, entries: Value::Array(entries) })
}

fn load_entries(app: &AppHandle) -> Result<Vec<Value>, String> {
    match library::load(app, LIBRARY_KEY)? {
        None => Ok(Vec::new()),
        Some(text) => match serde_json::from_str::<Value>(&text) {
            Ok(Value::Array(entries)) => Ok(entries),
            // Un fichero corrupto no se pisa: mejor no perder el catálogo.
            _ => Err("el catálogo privado en disco no es una lista JSON válida: no lo sobrescribo"
                .into()),
        },
    }
}

/// Fusión pura (sin disco) para poder testearla: `true` si se añadió.
pub fn merge(entries: &mut Vec<Value>, input: &EntryInput) -> Result<bool, String> {
    let source = source_json(input);
    let hash = info_hash_of(&source);
    let tmdb_id = json!(input.tmdb_id);

    let Some(index) = entries.iter().position(|entry| entry.get("tmdbId") == Some(&tmdb_id)) else {
        entries.insert(0, new_entry(input, source));
        return Ok(true);
    };

    let entry = &mut entries[index];
    let duplicated = entry
        .get("sources")
        .and_then(Value::as_array)
        .map(|sources| sources.iter().any(|old| same_source(old, &source, hash.as_deref())))
        .unwrap_or(false);
    if duplicated {
        return Ok(false);
    }

    match entry.get_mut("sources") {
        Some(Value::Array(sources)) => sources.push(source),
        _ => entry["sources"] = Value::Array(vec![source]),
    }
    // Los metadatos TMDB de la ficha actualizan los que hubiera (sin borrar).
    fill_metadata(entry, input);
    Ok(true)
}

fn new_entry(input: &EntryInput, source: Value) -> Value {
    let mut entry = Map::new();
    entry.insert("tmdbId".into(), json!(input.tmdb_id));
    entry.insert("mediaType".into(), json!(media_type(input)));
    entry.insert("title".into(), json!(display_title(input)));
    entry.insert("url".into(), json!(VERIFIED_URL));
    entry.insert("sources".into(), Value::Array(vec![source]));
    entry.insert("importedAt".into(), json!(now_ms()));
    entry.insert("verifiedEs".into(), json!(true));
    let mut entry = Value::Object(entry);
    fill_metadata(&mut entry, input);
    entry
}

fn fill_metadata(entry: &mut Value, input: &EntryInput) {
    let Some(fields) = entry.as_object_mut() else {
        return;
    };
    let mut set_text = |key: &str, value: &str| {
        let clean = value.trim();
        if !clean.is_empty() {
            fields.insert(key.to_string(), json!(clean));
        }
    };
    set_text("title", &display_title(input));
    set_text("mediaType", media_type(input));
    set_text("year", &input.year);
    if let Some(poster) = input.poster.as_deref() {
        set_text("poster", poster);
    }
    if let Some(backdrop) = input.backdrop.as_deref() {
        set_text("backdrop", backdrop);
    }
    if let Some(overview) = input.overview.as_deref() {
        set_text("overview", overview);
    }
    if let Some(imdb_id) = input.imdb_id.as_deref() {
        set_text("imdbId", imdb_id);
    }
    if let Some(rating) = input.rating.filter(|value| value.is_finite() && *value > 0.0) {
        fields.insert("rating".into(), json!(rating));
    }
    fields.entry("verifiedEs").or_insert(json!(true));
}

fn source_json(input: &EntryInput) -> Value {
    let source = &input.source;
    let mut map = Map::new();
    if !source.id.trim().is_empty() {
        map.insert("id".into(), json!(source.id.trim()));
    }
    map.insert("label".into(), json!(source.label.trim()));
    map.insert("quality".into(), json!(source.quality.trim()));
    map.insert("hdr".into(), json!(source.hdr.trim()));
    map.insert("audio".into(), json!(source.audio.trim()));
    if let Some(codec) = source.audio_codec.as_deref().map(str::trim).filter(|text| !text.is_empty()) {
        map.insert("audioCodec".into(), json!(codec));
    }
    map.insert("size".into(), json!(source.size.trim()));
    map.insert("uri".into(), json!(source.uri.trim()));
    if let Some(season) = source.season {
        map.insert("season".into(), json!(season));
    }
    if let Some(episode) = source.episode {
        map.insert("episode".into(), json!(episode));
    }
    if let Some(hash) = source
        .info_hash
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        map.insert("infoHash".into(), json!(hash.to_ascii_lowercase()));
    }
    Value::Object(map)
}

/// ¿Esa fuente ya está en el catálogo? Mismo enlace, mismo hash o misma
/// calidad del mismo episodio.
fn same_source(old: &Value, new: &Value, hash: Option<&str>) -> bool {
    let uri_of = |value: &Value| {
        value
            .get("uri")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string()
    };
    let old_uri = uri_of(old);
    let new_uri = uri_of(new);
    if !new_uri.is_empty() && old_uri.eq_ignore_ascii_case(&new_uri) {
        return true;
    }
    if let Some(hash) = hash {
        if info_hash_of(old).as_deref() == Some(hash) {
            return true;
        }
    }
    let quality = |value: &Value| {
        value
            .get("quality")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_lowercase()
    };
    let episode = |value: &Value| {
        (
            value.get("season").and_then(Value::as_u64),
            value.get("episode").and_then(Value::as_u64),
        )
    };
    !quality(new).is_empty() && quality(old) == quality(new) && episode(old) == episode(new)
}

/// Hash del torrent: el campo `infoHash` o un `magnet:` con `btih`.
fn info_hash_of(source: &Value) -> Option<String> {
    if let Some(hash) = source
        .get("infoHash")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        return Some(hash.to_ascii_lowercase());
    }
    let uri = source.get("uri").and_then(Value::as_str)?.trim();
    let rest = uri.strip_prefix("magnet:?")?;
    rest.split('&')
        .find_map(|part| part.strip_prefix("xt=urn:btih:"))
        .map(|hash| hash.trim().to_ascii_lowercase())
}

fn media_type(input: &EntryInput) -> &'static str {
    if input.media_type.trim().eq_ignore_ascii_case("tv") {
        "tv"
    } else {
        "movie"
    }
}

fn display_title(input: &EntryInput) -> String {
    let title = input.title.trim();
    if title.is_empty() {
        format!("Título {}", input.tmdb_id)
    } else {
        title.to_string()
    }
}

fn added_message(input: &EntryInput) -> String {
    let title = display_title(input);
    let episode = match (input.source.season, input.source.episode) {
        (Some(season), Some(episode)) => format!(" · T{season}E{episode}"),
        _ => String::new(),
    };
    let quality = input.source.quality.trim();
    let quality = if quality.is_empty() {
        String::new()
    } else {
        format!(" · {quality}")
    };
    format!("«{title}»{quality}{episode} añadida al catálogo privado")
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|span| span.as_millis())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(quality: &str, uri: &str, hash: Option<&str>) -> EntryInput {
        EntryInput {
            tmdb_id: 693134,
            media_type: "movie".into(),
            title: "Dune: Parte Dos".into(),
            year: "2024".into(),
            poster: Some("https://image.tmdb.org/t/p/w500/poster.jpg".into()),
            backdrop: None,
            overview: Some("Paul Atreides…".into()),
            rating: Some(8.2),
            imdb_id: Some("tt15239678".into()),
            source: SourceInput {
                id: "torbox-abc".into(),
                label: "Dune.Parte.Dos.2160p.HDR.x265".into(),
                quality: quality.into(),
                hdr: "HDR10".into(),
                audio: "Castellano 5.1".into(),
                audio_codec: Some("AC3".into()),
                size: "18.7 GB".into(),
                uri: uri.into(),
                season: None,
                episode: None,
                info_hash: hash.map(str::to_string),
            },
        }
    }

    #[test]
    fn crea_la_entrada_con_metadatos_tmdb_y_la_fuente() {
        let mut entries = Vec::new();
        assert!(merge(&mut entries, &input("2160p", "https://cdn/x.mkv", Some("ABC"))).unwrap());
        assert_eq!(entries.len(), 1);
        let entry = &entries[0];
        assert_eq!(entry["tmdbId"], 693134);
        assert_eq!(entry["mediaType"], "movie");
        assert_eq!(entry["year"], "2024");
        assert_eq!(entry["imdbId"], "tt15239678");
        assert_eq!(entry["sources"][0]["quality"], "2160p");
        assert_eq!(entry["sources"][0]["audioCodec"], "AC3");
        assert_eq!(entry["sources"][0]["infoHash"], "abc");
        // Los campos propios del catálogo siguen ahí.
        assert_eq!(entry["url"], VERIFIED_URL);
    }

    #[test]
    fn no_duplica_el_mismo_hash_aunque_cambie_el_enlace() {
        let mut entries = Vec::new();
        assert!(merge(&mut entries, &input("1080p", "https://cdn/a.mkv", Some("deadbeef"))).unwrap());
        // Enlace firmado nuevo del mismo torrent: mismo hash.
        assert!(!merge(&mut entries, &input("720p", "https://cdn/b.mkv", Some("deadbeef"))).unwrap());
        assert_eq!(entries[0]["sources"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn no_duplica_la_misma_calidad_del_mismo_episodio() {
        let mut entries = Vec::new();
        let mut first = input("1080p", "https://cdn/a.mkv", None);
        first.source.season = Some(1);
        first.source.episode = Some(2);
        assert!(merge(&mut entries, &first).unwrap());
        let mut second = input("1080p", "https://cdn/otro.mkv", None);
        second.source.season = Some(1);
        second.source.episode = Some(2);
        assert!(!merge(&mut entries, &second).unwrap());
        // Otra resolución del mismo capítulo sí entra.
        let mut third = input("720p", "https://cdn/b.mkv", None);
        third.source.season = Some(1);
        third.source.episode = Some(2);
        assert!(merge(&mut entries, &third).unwrap());
        assert_eq!(entries[0]["sources"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn suma_fuentes_a_la_entrada_que_ya_existe() {
        let mut entries = Vec::new();
        merge(&mut entries, &input("2160p", "https://cdn/4k.mkv", None)).unwrap();
        merge(&mut entries, &input("1080p", "https://cdn/hd.mkv", None)).unwrap();
        assert_eq!(entries.len(), 1, "un solo título, dos fuentes");
        assert_eq!(entries[0]["sources"].as_array().unwrap().len(), 2);
        assert_eq!(entries[0]["sources"][1]["quality"], "1080p");
    }

    #[test]
    fn conserva_lo_que_el_webview_no_manda() {
        let mut entries = vec![serde_json::json!({
            "tmdbId": 693134,
            "mediaType": "movie",
            "title": "Dune: Parte Dos",
            "url": "debrid://verificado",
            "importedAt": 1,
            "ownField": "no se toca",
            "sources": []
        })];
        merge(&mut entries, &input("1080p", "https://cdn/hd.mkv", None)).unwrap();
        assert_eq!(entries[0]["ownField"], "no se toca");
        assert_eq!(entries[0]["title"], "Dune: Parte Dos");
    }

    #[test]
    fn un_magnet_reconoce_su_hash() {
        let source = serde_json::json!({
            "uri": "magnet:?xt=urn:btih:ABCDEF123&dn=Peli",
            "quality": "1080p"
        });
        assert_eq!(info_hash_of(&source).as_deref(), Some("abcdef123"));
        let plain = serde_json::json!({ "uri": "https://cdn/x.mkv" });
        assert_eq!(info_hash_of(&plain), None);
    }
}

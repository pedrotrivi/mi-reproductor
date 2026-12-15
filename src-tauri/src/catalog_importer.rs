//! Importación de carpetas compartidas de 1Fichier y MediaFire.
//!
//! - **1Fichier** (`https://1fichier.com/dir/<id>`): no hay API pública, así que
//!   se descarga el HTML de la carpeta y se extraen las filas (`href`, nombre y
//!   tamaño). El parseo es a mano (búsquedas de texto acotadas) para no añadir
//!   dependencias y poder testearlo.
//! - **MediaFire** (`https://www.mediafire.com/folder/<folder_key>/…`): se usa
//!   su API pública JSON (`folder/get_content.php`) paginando con `chunk` hasta
//!   que `more_chunks` deje de ser `"yes"`. Cada archivo se convierte en su
//!   página (`/file/<quickkey>/<nombre>/file`). Si la carpeta raíz no tiene
//!   archivos directos sino subcarpetas (una por temporada, típicamente), se
//!   devuelven para que el usuario elija cuál importar.
//!
//! De cada nombre se sacan temporada y episodio (`S01E01`, `1x01`, `01x01`,
//! `E01`, `Episodio 3`…) y se agrupa todo por temporada, ordenado por episodio.
//! Si la carpeta son **películas** (sin numeración), se importa con
//! `MediaKind::Movies`: cada vídeo es una fuente suelta de la película.

use crate::release;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

/// Una carpeta de una serie no debería pasar de aquí.
const MAX_BYTES: usize = 8 * 1024 * 1024;

/// Tope de páginas de la API de MediaFire (100 archivos por página).
const MAX_CHUNKS: u32 = 100;

const MEDIAFIRE_API: &str = "https://www.mediafire.com/api/1.4/folder/get_content.php";

/// Qué se importa de la carpeta: una serie (por temporadas/episodios) o las
/// películas sueltas que contenga.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Series,
    Movies,
}

impl MediaKind {
    /// Id estable: coincide con `ImportKind` en `services/folderImport.ts`.
    pub fn id(self) -> &'static str {
        match self {
            MediaKind::Series => "series",
            MediaKind::Movies => "movies",
        }
    }

    /// Cualquier valor desconocido cae en serie, que es lo más habitual.
    pub fn from_id(id: Option<&str>) -> Self {
        match id.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some("movies") | Some("movie") | Some("peliculas") | Some("películas") => {
                MediaKind::Movies
            }
            _ => MediaKind::Series,
        }
    }
}

/// De dónde se importa la carpeta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Site {
    OneFichier,
    MediaFire,
}

impl Site {
    /// Id estable: coincide con `ImportedFolder.site` en el frontend.
    pub fn id(self) -> &'static str {
        match self {
            Site::OneFichier => "1fichier",
            Site::MediaFire => "mediafire",
        }
    }
}

/// Fila cruda de la tabla de la carpeta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderFile {
    pub url: String,
    pub name: String,
    pub size_bytes: u64,
}

/// Archivo de vídeo ya normalizado con los datos del release que muestra la
/// ficha. Lo comparten los episodios y las películas sueltas.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaFile {
    /// Nombre del archivo tal cual aparece en la carpeta.
    pub name: String,
    pub url: String,
    pub size_bytes: u64,
    pub size_label: String,
    /// "2160p", "1080p", "720p"… vacío si el nombre no lo declara.
    pub quality: String,
    /// "Dolby Vision", "HDR10", "HDR10+"… vacío si no hay dato.
    pub hdr: String,
    /// "Dolby Atmos 7.1", "DTS-HD MA"… "—" si no hay dato.
    pub audio: String,
    pub language: String,
}

/// Episodio ya normalizado: `MediaFile` + temporada y episodio.
///
/// El `flatten` mantiene el JSON plano de siempre (`season`, `episode`, `name`…)
/// para no romper `ImportedEpisode` en el frontend.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EpisodeSource {
    pub season: u32,
    pub episode: u32,
    #[serde(flatten)]
    pub file: MediaFile,
}

/// Subcarpeta de una carpeta raíz (en MediaFire, normalmente una temporada).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Subfolder {
    pub folder_key: String,
    pub name: String,
    pub file_count: u64,
    /// URL normalizada, lista para volver a llamar al import.
    pub url: String,
}

/// Resultado del import: temporadas ordenadas y episodios dentro de cada una,
/// o las películas sueltas de la carpeta.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedFolder {
    pub url: String,
    /// `1fichier` o `mediafire`.
    pub site: &'static str,
    /// `series` o `movies`: lo que se importó.
    pub kind: &'static str,
    pub tmdb_id: u64,
    /// `{ "1": [episodios ordenados], "2": […] }` (BTreeMap → claves ordenadas).
    /// Vacío en modo películas.
    pub seasons: BTreeMap<u32, Vec<EpisodeSource>>,
    /// Películas sueltas, ordenadas por nombre. Vacío en modo serie.
    pub files: Vec<MediaFile>,
    /// Total de fuentes importadas (episodios o películas).
    pub total: usize,
    /// Archivos descartados (extras, subtítulos, sin número de episodio…).
    pub skipped: usize,
    /// Subcarpetas de la raíz cuando no había archivos directos (MediaFire).
    /// En ese caso `total` es 0 y la UI deja elegir cuál importar.
    pub subfolders: Vec<Subfolder>,
}

// ---------------------------------------------------------------------------
// Descarga
// ---------------------------------------------------------------------------

/// Acepta una carpeta de 1Fichier o de MediaFire, con o sin esquema.
///
/// Devuelve el sitio y la URL normalizada (`1fichier.com/dir/…` tal cual,
/// `mediafire.com/folder/…` sin el nombre decorativo de la carpeta).
pub fn parse_folder(value: &str) -> Result<(Site, String), String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(
            "pega la URL de la carpeta (1fichier.com/dir/… o mediafire.com/folder/…)".into(),
        );
    }
    let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    let parsed = reqwest::Url::parse(&with_scheme)
        .map_err(|err| format!("la URL de la carpeta no es válida: {err}"))?;
    let host = parsed.host_str().unwrap_or("").trim_start_matches("www.").to_ascii_lowercase();
    match host.as_str() {
        "1fichier.com" => {
            if !parsed.path().to_ascii_lowercase().starts_with("/dir/") {
                return Err("la URL debe ser una carpeta: https://1fichier.com/dir/…".into());
            }
            Ok((Site::OneFichier, parsed.to_string()))
        }
        "mediafire.com" => {
            let key = mediafire_key(&parsed).ok_or_else(|| {
                "la URL debe ser una carpeta: https://www.mediafire.com/folder/…".to_string()
            })?;
            Ok((Site::MediaFire, mediafire_folder_url(&key)))
        }
        _ => Err("solo se pueden importar carpetas de 1fichier.com o mediafire.com".into()),
    }
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) TRVideos/0.1")
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(45))
        .build()
        .map_err(|err| format!("no pude crear el cliente HTTP: {err}"))
}

/// Descarga el HTML de una carpeta de 1Fichier ya normalizada.
pub async fn fetch(url: &str) -> Result<String, String> {
    let (site, url) = parse_folder(url)?;
    if site != Site::OneFichier {
        return Err("la descarga por HTML solo vale para carpetas de 1fichier.com".into());
    }
    let client = client()?;

    let response = client
        .get(&url)
        .header("accept", "text/html,application/xhtml+xml")
        .send()
        .await
        .map_err(|err| format!("no pude descargar la carpeta de 1fichier: {err}"))?;

    let status = response.status();
    if !status.is_success() {
        return Err(format!(
            "1fichier respondió {} al leer la carpeta: comprueba que sea pública",
            status.as_u16()
        ));
    }
    if let Some(length) = response.content_length() {
        if length as usize > MAX_BYTES {
            return Err("la carpeta es demasiado grande para importarla de una vez".into());
        }
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|err| format!("no pude leer la carpeta de 1fichier: {err}"))?;
    if bytes.len() > MAX_BYTES {
        return Err("la carpeta es demasiado grande para importarla de una vez".into());
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Descarga + parseo + agrupación, listo para el comando de Tauri.
pub async fn import(url: &str, tmdb_id: u64, kind: MediaKind) -> Result<ImportedFolder, String> {
    match parse_folder(url)? {
        (Site::OneFichier, normalized) => import_onefichier(&normalized, tmdb_id, kind).await,
        (Site::MediaFire, normalized) => import_mediafire(&normalized, tmdb_id, kind).await,
    }
}

async fn import_onefichier(
    url: &str,
    tmdb_id: u64,
    kind: MediaKind,
) -> Result<ImportedFolder, String> {
    let html = fetch(url).await?;
    let files = parse_rows(&html);
    if files.is_empty() {
        return Err(
            "no encontré archivos en esa carpeta: revisa que sea pública y que tenga enlaces de 1fichier"
                .into(),
        );
    }
    finish(Site::OneFichier, url, tmdb_id, kind, files)
}

// ---------------------------------------------------------------------------
// MediaFire (API JSON)
// ---------------------------------------------------------------------------

/// Una página de `folder/get_content`: archivos o subcarpetas, y si hay más.
#[derive(Debug, Default)]
struct MediaFirePage {
    files: Vec<FolderFile>,
    folders: Vec<Subfolder>,
    more: bool,
}

async fn import_mediafire(
    url: &str,
    tmdb_id: u64,
    kind: MediaKind,
) -> Result<ImportedFolder, String> {
    let key = reqwest::Url::parse(url)
        .ok()
        .and_then(|parsed| mediafire_key(&parsed))
        .ok_or_else(|| "la URL debe ser una carpeta: https://www.mediafire.com/folder/…".to_string())?;
    let client = client()?;

    // 1) Archivos de la carpeta, página a página.
    let mut files = Vec::new();
    let mut chunk = 1;
    loop {
        let page = mediafire_page(&client, &key, "files", chunk).await?;
        files.extend(page.files);
        if !page.more {
            break;
        }
        chunk += 1;
        if chunk > MAX_CHUNKS {
            return Err("la carpeta tiene demasiadas páginas para importarla de una vez".into());
        }
    }

    if !files.is_empty() {
        return finish(Site::MediaFire, url, tmdb_id, kind, files);
    }

    // 2) Sin archivos directos: puede ser una carpeta de temporadas. Se
    //    devuelven sus subcarpetas para que el usuario elija cuál importar.
    let mut subfolders = Vec::new();
    let mut chunk = 1;
    loop {
        let page = mediafire_page(&client, &key, "folders", chunk).await?;
        subfolders.extend(page.folders);
        if !page.more {
            break;
        }
        chunk += 1;
        if chunk > MAX_CHUNKS {
            return Err("la carpeta tiene demasiadas páginas para importarla de una vez".into());
        }
    }
    if subfolders.is_empty() {
        return Err(
            "no encontré archivos ni subcarpetas en esa carpeta: revisa que sea pública".into(),
        );
    }
    Ok(ImportedFolder {
        url: url.to_string(),
        site: Site::MediaFire.id(),
        kind: kind.id(),
        tmdb_id,
        seasons: BTreeMap::new(),
        files: Vec::new(),
        total: 0,
        skipped: 0,
        subfolders,
    })
}

async fn mediafire_page(
    client: &reqwest::Client,
    folder_key: &str,
    content_type: &str,
    chunk: u32,
) -> Result<MediaFirePage, String> {
    let chunk_text = chunk.to_string();
    let response = client
        .get(MEDIAFIRE_API)
        .query(&[
            ("r", "1"),
            ("content_type", content_type),
            ("folder_key", folder_key),
            ("response_format", "json"),
            ("chunk", chunk_text.as_str()),
        ])
        .send()
        .await
        .map_err(|err| format!("no pude consultar la API de MediaFire: {err}"))?;

    let status = response.status();
    if !status.is_success() {
        return Err(format!(
            "MediaFire respondió {} al leer la carpeta: comprueba que sea pública",
            status.as_u16()
        ));
    }
    let body = response
        .text()
        .await
        .map_err(|err| format!("no pude leer la carpeta de MediaFire: {err}"))?;
    if body.len() > MAX_BYTES {
        return Err("la carpeta es demasiado grande para importarla de una vez".into());
    }
    let json: Value = serde_json::from_str(&body)
        .map_err(|err| format!("MediaFire no devolvió JSON válido: {err}"))?;
    parse_mediafire_page(&json, content_type)
}

/// Interpreta `{"response": {..., "folder_content": {…}}}`.
fn parse_mediafire_page(json: &Value, content_type: &str) -> Result<MediaFirePage, String> {
    let response = json
        .get("response")
        .ok_or_else(|| "MediaFire devolvió una respuesta inesperada".to_string())?;
    let result = response.get("result").and_then(Value::as_str).unwrap_or("Success");
    if !result.eq_ignore_ascii_case("success") {
        let message = response
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("no pude leer la carpeta: revisa que sea pública");
        return Err(format!("MediaFire: {message}"));
    }
    // Una carpeta vacía puede no traer `folder_content`.
    let Some(content) = response.get("folder_content") else {
        return Ok(MediaFirePage::default());
    };
    let more = content
        .get("more_chunks")
        .and_then(Value::as_str)
        .is_some_and(|value| value.eq_ignore_ascii_case("yes"));
    let mut page = MediaFirePage { more, ..Default::default() };

    if content_type == "folders" {
        for item in array(content, "folders") {
            // La API real usa `folderkey` (sin guion bajo); se aceptan ambos.
            let folder_key = first_text(item, &["folderkey", "folder_key"]);
            if folder_key.is_empty() {
                continue;
            }
            let name = text(item, "name");
            page.folders.push(Subfolder {
                url: mediafire_folder_url(&folder_key),
                name: if name.is_empty() { folder_key.clone() } else { name },
                file_count: integer(item, "file_count"),
                folder_key,
            });
        }
    } else {
        for item in array(content, "files") {
            let quickkey = text(item, "quickkey");
            let filename = text(item, "filename");
            if quickkey.is_empty() || filename.is_empty() {
                continue;
            }
            page.files.push(FolderFile {
                url: mediafire_file_url(&quickkey, &filename),
                name: filename,
                size_bytes: integer(item, "size"),
            });
        }
    }
    Ok(page)
}

fn array<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

/// Texto de un campo (MediaFire mezcla strings y números).
fn text(value: &Value, key: &str) -> String {
    match value.get(key) {
        Some(Value::String(text)) => text.trim().to_string(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

/// Primer campo no vacío de los nombres dados (`folderkey` vs `folder_key`).
fn first_text(value: &Value, keys: &[&str]) -> String {
    for key in keys {
        let found = text(value, key);
        if !found.is_empty() {
            return found;
        }
    }
    String::new()
}

/// Entero de un campo, que la API envía como string (`"size": "123"`).
fn integer(value: &Value, key: &str) -> u64 {
    match value.get(key) {
        Some(Value::Number(number)) => number.as_u64().unwrap_or(0),
        Some(Value::String(text)) => text.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

/// Clave de carpeta de `mediafire.com/folder/<key>[/<nombre>]`.
fn mediafire_key(parsed: &reqwest::Url) -> Option<String> {
    let host = parsed.host_str()?.trim_start_matches("www.").to_ascii_lowercase();
    if host != "mediafire.com" {
        return None;
    }
    let mut parts = parsed.path().trim_start_matches('/').split('/');
    if !parts.next()?.eq_ignore_ascii_case("folder") {
        return None;
    }
    let key = parts.next()?.trim();
    let valid = !key.is_empty()
        && key.len() <= 64
        && key.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_');
    valid.then(|| key.to_string())
}

/// `folder_key` → URL de carpeta normalizada.
fn mediafire_folder_url(folder_key: &str) -> String {
    format!("https://www.mediafire.com/folder/{}", encode_segment(folder_key))
}

/// Enlace de episodio: `https://www.mediafire.com/file/<quickkey>/<nombre>/file`.
fn mediafire_file_url(quickkey: &str, filename: &str) -> String {
    format!(
        "https://www.mediafire.com/file/{}/{}/file",
        encode_segment(quickkey),
        encode_segment(filename)
    )
}

/// Percent-encode de un segmento de ruta (deja `A-Z a-z 0-9 - _ . ~`).
fn encode_segment(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        let ch = *byte as char;
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '~') {
            out.push(ch);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Normaliza un archivo con los datos del release que muestra la ficha.
fn media_file(file: &FolderFile) -> MediaFile {
    let parsed = release::parse(&file.name, "", file.size_bytes, &[]);
    // `tier` sigue siendo SD sin resolución; solo se etiqueta lo que el nombre
    // declara, para no inventar "1080p" donde no lo hay.
    let quality = if !parsed.resolution.is_empty() {
        parsed.resolution.clone()
    } else if parsed.tier == release::Tier::Sd {
        String::new()
    } else {
        parsed.tier.label().to_string()
    };
    MediaFile {
        name: file.name.clone(),
        url: file.url.clone(),
        size_bytes: file.size_bytes,
        size_label: release::human_size(file.size_bytes),
        quality,
        hdr: parsed.hdr.first().cloned().unwrap_or_default(),
        audio: parsed.audio_label,
        language: parsed.language_label,
    }
}

/// Agrupa los archivos según lo que se importa y valida que haya algo.
fn finish(
    site: Site,
    url: &str,
    tmdb_id: u64,
    kind: MediaKind,
    files: Vec<FolderFile>,
) -> Result<ImportedFolder, String> {
    let base = ImportedFolder {
        url: url.to_string(),
        site: site.id(),
        kind: kind.id(),
        tmdb_id,
        seasons: BTreeMap::new(),
        files: Vec::new(),
        total: 0,
        skipped: 0,
        subfolders: Vec::new(),
    };

    match kind {
        MediaKind::Series => {
            // Se cuenta antes de mover: si hay vídeos pero ninguno se puede
            // numerar, lo más probable es que la carpeta sean películas.
            let videos = files
                .iter()
                .filter(|file| release::is_video_name(&file.name))
                .count();
            let (seasons, skipped) = group_by_season(files);
            let total: usize = seasons.values().map(Vec::len).sum();
            if total == 0 {
                let hint = if videos > 0 {
                    format!(
                        " (encontré {videos} vídeos sin número de episodio: si son películas, importa la carpeta como «Película»)"
                    )
                } else {
                    String::new()
                };
                return Err(format!(
                    "no encontré episodios en los nombres de la carpeta (S01E01, 1x01, E01…){hint}"
                ));
            }
            Ok(ImportedFolder { seasons, total, skipped, ..base })
        }
        MediaKind::Movies => {
            let (files, skipped) = movie_files(files);
            if files.is_empty() {
                return Err(
                    "no encontré vídeos en esa carpeta: revisa que sea pública y que tenga archivos .mkv o .mp4"
                        .into(),
                );
            }
            let total = files.len();
            Ok(ImportedFolder { files, total, skipped, ..base })
        }
    }
}

// ---------------------------------------------------------------------------
// Parseo del HTML
// ---------------------------------------------------------------------------

/// Filas de la tabla: `<tr>` con un enlace a `1fichier.com/?…` y su tamaño.
pub fn parse_rows(html: &str) -> Vec<FolderFile> {
    // Las búsquedas se hacen en minúsculas; `to_ascii_lowercase` conserva los
    // offsets de byte, así que el índice vale igual para el original.
    let lower = html.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut cursor = 0usize;

    while let Some(offset) = lower[cursor..].find("<tr") {
        let start = cursor + offset;
        let Some(end_offset) = lower[start..].find("</tr>") else {
            break;
        };
        let end = start + end_offset;
        let chunk = &html[start..end];
        let lower_chunk = &lower[start..end];
        if let Some((url, name)) = anchor(chunk, lower_chunk) {
            if seen.insert(url.clone()) {
                let size_bytes = cell_size(lower_chunk, chunk).unwrap_or(0);
                out.push(FolderFile { url, name, size_bytes });
            }
        }
        cursor = end + "</tr>".len();
    }
    out
}

/// Primer `<a href="https://1fichier.com/?…">Nombre</a>` del fragmento.
///
/// `original` y `lower` son el mismo fragmento, uno tal cual y otro en
/// minúsculas: `to_ascii_lowercase` conserva los offsets de byte.
fn anchor(original: &str, lower: &str) -> Option<(String, String)> {
    let mut cursor = 0usize;
    while let Some(offset) = lower[cursor..].find("<a ") {
        let start = cursor + offset;
        let Some(close_offset) = lower[start..].find('>') else {
            return None;
        };
        let open_end = start + close_offset;
        let tag = &original[start..open_end];
        let tag_lower = &lower[start..open_end];
        if let Some(href) = attribute(tag, tag_lower, "href") {
            let href = decode(&href);
            if is_file_link(&href) {
                let text_start = open_end + 1;
                let text_end = lower[text_start..]
                    .find("</a>")
                    .map(|end| text_start + end)?;
                let name = clean_text(&original[text_start..text_end]);
                if !name.is_empty() {
                    return Some((href, name));
                }
            }
        }
        cursor = open_end + 1;
    }
    None
}

/// Valor de un atributo dentro de la etiqueta de apertura (comillas simples o dobles).
fn attribute(tag: &str, tag_lower: &str, name: &str) -> Option<String> {
    let mut cursor = 0usize;
    while let Some(offset) = tag_lower[cursor..].find(name) {
        let start = cursor + offset;
        // `data-href` no es `href`: el carácter anterior debe ser un separador.
        let before_ok = start == 0 || !tag_lower.as_bytes()[start - 1].is_ascii_alphanumeric();
        if !before_ok {
            cursor = start + name.len();
            continue;
        }
        let mut value_start = start + name.len();
        while value_start < tag.len() && tag_lower.as_bytes()[value_start].is_ascii_whitespace() {
            value_start += 1;
        }
        if tag_lower.as_bytes().get(value_start) != Some(&b'=') {
            cursor = start + name.len();
            continue;
        }
        value_start += 1;
        while value_start < tag.len() && tag_lower.as_bytes()[value_start].is_ascii_whitespace() {
            value_start += 1;
        }
        let quote = *tag_lower.as_bytes().get(value_start)?;
        if quote != b'"' && quote != b'\'' {
            return None;
        }
        let inner = value_start + 1;
        let end = tag_lower[inner..].find(quote as char)?;
        return Some(tag[inner..inner + end].to_string());
    }
    None
}

fn is_file_link(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("https://1fichier.com/?") || lower.starts_with("http://1fichier.com/?")
}

/// Tamaño de la primera celda que contenga algo como "1.23 GB".
///
/// Solo se miran celdas cortas: la celda del nombre puede llevar "1080p" y
/// palabras que se parezcan a una unidad, y nunca debe confundirse con el tamaño.
fn cell_size(lower: &str, original: &str) -> Option<u64> {
    let mut cursor = 0usize;
    let mut saw_cell = false;
    while let Some(offset) = lower[cursor..].find("<td") {
        saw_cell = true;
        let start = cursor + offset;
        let Some(open_end) = lower[start..].find('>') else {
            return None;
        };
        let content_start = start + open_end + 1;
        let Some(close_offset) = lower[content_start..].find("</td>") else {
            return None;
        };
        let content_end = content_start + close_offset;
        let text = clean_text(&original[content_start..content_end]);
        if text.chars().count() <= 24 {
            if let Some(size) = size_of_text(&text) {
                return Some(size);
            }
        }
        cursor = content_end + "</td>".len();
    }
    // Sin celdas (algunas carpetas usan <div>): último intento sobre la fila.
    if saw_cell {
        None
    } else {
        size_of_text(&clean_text(original))
    }
}

/// "1.23 GB" / "1,23 GB" / "1 234 MB" → bytes.
pub fn size_of_text(value: &str) -> Option<u64> {
    let lower = value.to_lowercase();
    for (unit, multiplier) in [("tb", 1e12f64), ("gb", 1e9), ("mb", 1e6), ("kb", 1e3)] {
        if let Some(position) = lower.find(unit) {
            let number = trailing_number(&lower[..position])?;
            return Some((number * multiplier) as u64);
        }
    }
    None
}

fn trailing_number(text: &str) -> Option<f64> {
    let mut tail = String::new();
    for ch in text.chars().rev() {
        if ch.is_ascii_digit() || ch == '.' || ch == ',' || ch.is_whitespace() {
            tail.push(ch);
        } else {
            break;
        }
    }
    let number: String = tail
        .chars()
        .rev()
        .filter(|ch| !ch.is_whitespace())
        .collect::<String>()
        .replace(',', ".");
    if !number.chars().any(|ch| ch.is_ascii_digit()) {
        return None;
    }
    number.trim_matches('.').parse::<f64>().ok()
}

/// Quita etiquetas HTML y decodifica las entidades más comunes.
fn clean_text(value: &str) -> String {
    let lower = value.to_ascii_lowercase();
    let mut out = String::new();
    let mut cursor = 0usize;
    while let Some(open) = lower[cursor..].find('<') {
        let open = cursor + open;
        out.push_str(&value[cursor..open]);
        match lower[open..].find('>') {
            Some(close) => cursor = open + close + 1,
            None => break,
        }
    }
    if cursor < value.len() {
        out.push_str(&value[cursor..]);
    }
    decode(&out).split_whitespace().collect::<Vec<_>>().join(" ")
}

fn decode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(position) = rest.find('&') {
        out.push_str(&rest[..position]);
        let tail = &rest[position..];
        let Some(end) = tail.find(';').filter(|end| *end <= 10) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let entity = &tail[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some(' '),
            _ => numeric_entity(entity),
        };
        match decoded {
            Some(ch) => {
                out.push(ch);
                rest = &tail[end + 1..];
            }
            None => {
                out.push_str(&tail[..=end]);
                rest = &tail[end + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn numeric_entity(entity: &str) -> Option<char> {
    let code = entity.strip_prefix('#')?;
    let value = match code.strip_prefix('x').or_else(|| code.strip_prefix('X')) {
        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
        None => code.parse::<u32>().ok()?,
    };
    char::from_u32(value)
}

// ---------------------------------------------------------------------------
// Temporada y episodio
// ---------------------------------------------------------------------------

/// `S01E01`, `1x01`, `01x01`, `Temporada 1 Episodio 2`, `E03`, `Episodio 4`…
///
/// Si el nombre solo trae episodio, se asigna a la temporada 1.
pub fn parse_season_episode(text: &str) -> Option<(u32, u32)> {
    let chars: Vec<char> = text.to_lowercase().chars().collect();
    let len = chars.len();

    // S01E01 · S01.E01 · S01 E01 · S01-E01
    for index in 0..len {
        if chars[index] != 's' || !boundary(&chars, index) {
            continue;
        }
        let Some((season, next)) = number(&chars, index + 1, 1, 2) else {
            continue;
        };
        let mut cursor = next;
        if cursor < len && matches!(chars[cursor], ' ' | '.' | '_' | '-') {
            cursor += 1;
        }
        if cursor < len && chars[cursor] == 'e' {
            if let Some((episode, _)) = number(&chars, cursor + 1, 1, 3) {
                return Some((season, episode));
            }
        }
    }

    // 1x01 · 01x01
    for index in 0..len {
        if !chars[index].is_ascii_digit() || !boundary(&chars, index) {
            continue;
        }
        let Some((season, next)) = number(&chars, index, 1, 2) else {
            continue;
        };
        if next < len && chars[next] == 'x' {
            if let Some((episode, _)) = number(&chars, next + 1, 1, 3) {
                return Some((season, episode));
            }
        }
    }

    // "Temporada 2 … Episodio 5"
    if let (Some(season), Some(episode)) = (
        number_after_word(&chars, "temporada"),
        number_after_word(&chars, "episodio"),
    ) {
        return Some((season, episode));
    }

    // Solo episodio: E03, EP03, Ep. 3, Episodio 4, Capítulo 6
    for word in ["episodio", "capítulo", "capitulo", "ep", "e"] {
        if let Some(episode) = number_after_word(&chars, word) {
            return Some((1, episode));
        }
    }
    None
}

fn boundary(chars: &[char], index: usize) -> bool {
    index == 0 || !chars[index - 1].is_alphanumeric()
}

/// Lee 1..=max dígitos desde `start` y devuelve el número y el índice siguiente.
fn number(chars: &[char], start: usize, min: usize, max: usize) -> Option<(u32, usize)> {
    let mut cursor = start;
    let mut digits = String::new();
    while cursor < chars.len() && chars[cursor].is_ascii_digit() && digits.len() < max {
        digits.push(chars[cursor]);
        cursor += 1;
    }
    if digits.len() < min {
        return None;
    }
    // Un número pegado a más dígitos ("1080p" → 1 antes de "080p") no cuenta.
    if cursor < chars.len() && chars[cursor].is_ascii_digit() {
        return None;
    }
    Some((digits.parse().ok()?, cursor))
}

/// Busca `palabra` como palabra completa y devuelve el primer número que la sigue.
fn number_after_word(chars: &[char], word: &str) -> Option<u32> {
    let needle: Vec<char> = word.chars().collect();
    if needle.is_empty() || needle.len() > chars.len() {
        return None;
    }
    for start in 0..=chars.len() - needle.len() {
        if chars[start..start + needle.len()] != needle[..] {
            continue;
        }
        let before_ok = start == 0 || !chars[start - 1].is_alphanumeric();
        let after = start + needle.len();
        // "E05"/"EP3" llevan el número pegado; "Episodio 4" lo lleva separado.
        let after_ok = after >= chars.len()
            || !chars[after].is_alphanumeric()
            || chars[after].is_ascii_digit();
        if !(before_ok && after_ok) {
            continue;
        }
        let mut cursor = after;
        // "Ep. 3", "Episodio 4", "E-03": separadores habituales.
        while cursor < chars.len() && matches!(chars[cursor], ' ' | '.' | ':' | '-' | '_' | '#') {
            cursor += 1;
        }
        if let Some((value, _)) = number(chars, cursor, 1, 3) {
            return Some(value);
        }
    }
    None
}

/// `01-El Guerrero de los Hielos.mkv` → 1.
///
/// Muchas carpetas de MediaFire no usan `SxxExx`: solo numeran el episodio al
/// principio del nombre. Se exige 1–3 dígitos seguidos de un separador para no
/// confundir resoluciones (`1080p`, 4 dígitos; `720p`, pegados a una letra) ni
/// años (`1989`).
pub fn leading_episode(name: &str) -> Option<u32> {
    let name = name.trim_start();
    let digits: String = name.chars().take_while(|ch| ch.is_ascii_digit()).take(4).collect();
    if digits.is_empty() || digits.len() > 3 {
        return None;
    }
    // Los dígitos son ASCII, así que el corte por bytes es seguro.
    let separator = name[digits.len()..].chars().next()?;
    if !matches!(separator, '-' | '.' | '_' | ' ') {
        return None;
    }
    let value: u32 = digits.parse().ok()?;
    (value >= 1).then_some(value)
}

/// Vídeos de la carpeta como películas sueltas, ordenados por nombre.
pub fn movie_files(files: Vec<FolderFile>) -> (Vec<MediaFile>, usize) {
    let mut movies = Vec::new();
    let mut skipped = 0usize;
    for file in files {
        if !release::is_video_name(&file.name) {
            skipped += 1;
            continue;
        }
        movies.push(media_file(&file));
    }
    // Orden natural del nombre: "01-…", "02-…" quedan en su sitio y las
    // películas sin número se ordenan alfabéticamente.
    movies.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    (movies, skipped)
}

/// Agrupa por temporada y ordena cada lista por número de episodio.
pub fn group_by_season(files: Vec<FolderFile>) -> (BTreeMap<u32, Vec<EpisodeSource>>, usize) {
    let mut seasons: BTreeMap<u32, Vec<EpisodeSource>> = BTreeMap::new();
    let mut skipped = 0usize;

    for file in files {
        if !release::is_video_name(&file.name) {
            skipped += 1;
            continue;
        }
        // Primero el parser completo (`S01E01`, `1x01`, `E01`, `Episodio 3`…);
        // si el nombre no lo declara, se acepta la numeración inicial de la
        // carpeta ("01-Nombre.mkv") como temporada 1.
        let Some((season, episode)) = parse_season_episode(&file.name)
            .or_else(|| leading_episode(&file.name).map(|episode| (1, episode)))
        else {
            skipped += 1;
            continue;
        };
        seasons.entry(season).or_default().push(EpisodeSource {
            season,
            episode,
            file: media_file(&file),
        });
    }

    for list in seasons.values_mut() {
        list.sort_by_key(|episode| episode.episode);
    }
    (seasons, skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HTML: &str = r#"
    <table class="preview1">
      <tr><td><input type="checkbox"></td>
          <td><a href="https://1fichier.com/?aaa111">Breaking.Bad.S01E01.1080p.mkv</a></td>
          <td>4.12 GB</td></tr>
      <tr><td><input type="checkbox"></td>
          <td><a href="https://1fichier.com/?bbb222">Breaking.Bad.S01E02.1080p.mkv</a></td>
          <td>4,05 GB</td></tr>
      <tr><td></td><td><a href="https://1fichier.com/?ccc333">Breaking.Bad.1x03.720p.mkv</a></td>
          <td>1 234 MB</td></tr>
      <tr><td></td><td><a href="https://1fichier.com/?ddd444">Extras &amp; trailers.nfo</a></td>
          <td>2 KB</td></tr>
    </table>"#;

    #[test]
    fn extrae_las_filas_con_enlace_nombre_y_tamano() {
        let rows = parse_rows(HTML);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].url, "https://1fichier.com/?aaa111");
        assert_eq!(rows[0].name, "Breaking.Bad.S01E01.1080p.mkv");
        assert_eq!(rows[0].size_bytes, 4_120_000_000);
        assert_eq!(rows[1].size_bytes, 4_050_000_000);
        assert_eq!(rows[2].size_bytes, 1_234_000_000);
        // Las entidades HTML se decodifican.
        assert_eq!(rows[3].name, "Extras & trailers.nfo");
    }

    #[test]
    fn entiende_la_tabla_real_de_1fichier() {
        // Estructura real de https://1fichier.com/dir/… (2026).
        let html = r#"<table class="preview1"><tr>
            <td class="file-obj" data-do="0.og48hpg9zqzr3ymxhitk" style="vertical-align:middle;word-break:break-all">
              <a href="https://1fichier.com/?og48hpg9zqzr3ymxhitk" target="_blank" rel="noopener" title="Download X">La maravillosa Sra. Maisel - S01E01 - Episodio 1 (1080p AMZN WEB-DL audio es-419 en subt es-419 en) [GDriveLatinoHD].mkv</a>
            </td>
            <td style="white-space:nowrap">3.88 GB</td>
            <td style="white-space:nowrap">2026-07-04 00:07</td>
        </tr></table>"#;
        let rows = parse_rows(html);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].url, "https://1fichier.com/?og48hpg9zqzr3ymxhitk");
        assert!(rows[0].name.ends_with(".mkv"));
        // El nombre largo de la primera celda no se confunde con el tamaño.
        assert_eq!(rows[0].size_bytes, 3_880_000_000);
        assert_eq!(parse_season_episode(&rows[0].name), Some((1, 1)));
    }

    #[test]
    fn ignora_enlaces_que_no_son_de_1fichier() {
        let html = r#"<tr><td><a href="https://example.com/file">x.mkv</a></td><td>1 GB</td></tr>"#;
        assert!(parse_rows(html).is_empty());
    }

    #[test]
    fn lee_tamanos_en_varios_formatos() {
        assert_eq!(size_of_text("4.12 GB"), Some(4_120_000_000));
        assert_eq!(size_of_text("4,05 GB"), Some(4_050_000_000));
        assert_eq!(size_of_text("1 234 MB"), Some(1_234_000_000));
        assert_eq!(size_of_text("700 KB"), Some(700_000));
        assert_eq!(size_of_text("—"), None);
    }

    #[test]
    fn parsea_los_formatos_de_temporada_y_episodio() {
        assert_eq!(parse_season_episode("Serie.S01E04.1080p.mkv"), Some((1, 4)));
        assert_eq!(parse_season_episode("Serie.s2e10.mkv"), Some((2, 10)));
        assert_eq!(parse_season_episode("Serie.S01.E07.mkv"), Some((1, 7)));
        assert_eq!(parse_season_episode("Serie.1X01.mkv"), Some((1, 1)));
        assert_eq!(parse_season_episode("Serie.03x12.mkv"), Some((3, 12)));
        // Solo episodio: temporada 1.
        assert_eq!(parse_season_episode("Serie.E05.mkv"), Some((1, 5)));
        assert_eq!(parse_season_episode("Serie.Ep. 06.mkv"), Some((1, 6)));
        assert_eq!(parse_season_episode("Serie.Episodio 8.mkv"), Some((1, 8)));
        assert_eq!(parse_season_episode("Serie.Capítulo 9.mkv"), Some((1, 9)));
        // Temporada explícita sin formato SxxExx.
        assert_eq!(
            parse_season_episode("Serie Temporada 2 Episodio 5.mkv"),
            Some((2, 5))
        );
        // Sin datos no inventamos nada.
        assert_eq!(parse_season_episode("Serie.1080p.x264-Grupo.mkv"), None);
        assert_eq!(parse_season_episode("Pelicula.2160p.mkv"), None);
    }

    #[test]
    fn acepta_la_numeracion_inicial_de_las_carpetas() {
        assert_eq!(leading_episode("01-Las Leyendas de una Nueva era.mkv"), Some(1));
        assert_eq!(leading_episode("02-Cuando Seiya viste la Armadura.mkv"), Some(2));
        assert_eq!(leading_episode("06 La Legenda del Santuario.mkv"), Some(6));
        assert_eq!(leading_episode("7. El final.mkv"), Some(7));
        // Resoluciones y años no son episodios.
        assert_eq!(leading_episode("1080p.Pelicula.mkv"), None);
        assert_eq!(leading_episode("720p.mkv"), None);
        assert_eq!(leading_episode("Pelicula.2160p.mkv"), None);
        assert_eq!(leading_episode("Los Caballeros del Zodiaco - Contra lucifer (1989).mkv"), None);
        assert_eq!(leading_episode("01.mkv"), Some(1), "un archivo numerado también es un episodio");

        // Y el agrupado lo usa cuando no hay SxxExx.
        let files = vec![
            FolderFile { url: "u2".into(), name: "02-Segundo.mkv".into(), size_bytes: 2 },
            FolderFile { url: "u1".into(), name: "01-Primero.mkv".into(), size_bytes: 1 },
            FolderFile { url: "up".into(), name: "Los Caballeros del Zodiaco (1989).mkv".into(), size_bytes: 3 },
        ];
        let (seasons, skipped) = group_by_season(files);
        assert_eq!(skipped, 1, "la película sin número se descarta");
        let list = &seasons[&1];
        assert_eq!(list.iter().map(|episode| episode.episode).collect::<Vec<_>>(), vec![1, 2]);
    }

    #[test]
    fn en_modo_peliculas_no_hace_falta_numeracion() {
        let files = vec![
            FolderFile {
                url: "u1".into(),
                name: "Los Caballeros del Zodiaco - La Batalla de los Dioses (1988).mkv".into(),
                size_bytes: 1_500_000_000,
            },
            FolderFile {
                url: "u2".into(),
                name: "06 La Legenda del Santuario.mkv".into(),
                size_bytes: 2_000_000_000,
            },
            FolderFile { url: "u3".into(), name: "caratula.jpg".into(), size_bytes: 10 },
        ];

        let (movies, skipped) = movie_files(files.clone());
        assert_eq!(skipped, 1, "la imagen no es una película");
        assert_eq!(movies.len(), 2);
        // Orden por nombre: "06…" va antes que "Los…".
        assert_eq!(movies[0].name, "06 La Legenda del Santuario.mkv");
        assert_eq!(movies[1].size_label, "1.50 GB");

        let folder = finish(Site::MediaFire, "https://x/folder/a", 7, MediaKind::Movies, files)
            .unwrap();
        assert_eq!(folder.kind, "movies");
        assert_eq!(folder.total, 2);
        assert_eq!(folder.skipped, 1);
        assert!(folder.seasons.is_empty());

        // JSON plano y sin temporada/episodio: es una película, no un episodio.
        let json = serde_json::to_value(&folder).unwrap();
        assert_eq!(json["kind"], "movies");
        assert_eq!(json["files"][1]["name"], "Los Caballeros del Zodiaco - La Batalla de los Dioses (1988).mkv");
        assert_eq!(json["files"][1]["sizeBytes"], 1_500_000_000u64);
        assert!(json["files"][1].get("season").is_none());
        assert!(json["files"][1].get("episode").is_none());
    }

    #[test]
    fn si_no_hay_numeracion_sugiere_el_modo_peliculas() {
        let files = vec![FolderFile {
            url: "u".into(),
            name: "Dune.Parte.Dos.2024.2160p.mkv".into(),
            size_bytes: 1,
        }];
        let error = finish(Site::MediaFire, "u", 1, MediaKind::Series, files).unwrap_err();
        assert!(error.contains("Película"), "el aviso debe sugerir el modo películas: {error}");
    }

    #[test]
    fn los_episodios_mantienen_el_json_plano() {
        let files = vec![FolderFile {
            url: "u".into(),
            name: "Serie.S02E03.1080p.mkv".into(),
            size_bytes: 1_000,
        }];
        let (seasons, _) = group_by_season(files);
        let json = serde_json::to_value(&seasons[&2][0]).unwrap();
        assert_eq!(json["season"], 2);
        assert_eq!(json["episode"], 3);
        assert_eq!(json["name"], "Serie.S02E03.1080p.mkv");
        assert_eq!(json["sizeLabel"], "1 KB");
        assert_eq!(json["quality"], "1080p");
    }

    #[test]
    fn agrupa_por_temporada_y_ordena_episodios() {
        let files = parse_rows(HTML);
        let (seasons, skipped) = group_by_season(files);
        assert_eq!(skipped, 1, "el .nfo no es un episodio");
        assert_eq!(seasons.len(), 1);
        let list = &seasons[&1];
        assert_eq!(list.len(), 3);
        assert_eq!(
            list.iter().map(|episode| episode.episode).collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
        assert_eq!(list[0].file.quality, "1080p");
        assert_eq!(list[2].file.quality, "720p");
        assert_eq!(list[0].file.size_label, "4.12 GB");
    }

    #[test]
    fn la_url_de_la_carpeta_se_normaliza() {
        assert_eq!(
            parse_folder(" 1fichier.com/dir/abc ").unwrap(),
            (Site::OneFichier, "https://1fichier.com/dir/abc".to_string())
        );
        assert!(parse_folder("https://1fichier.com/?file").is_err());
        assert!(parse_folder("https://mega.nz/dir/abc").is_err());
    }

    #[test]
    fn admite_carpetas_de_mediafire() {
        assert_eq!(
            parse_folder("https://www.mediafire.com/folder/abc123/Pelicula").unwrap(),
            (Site::MediaFire, "https://www.mediafire.com/folder/abc123".to_string())
        );
        assert_eq!(
            parse_folder("mediafire.com/folder/abc123/").unwrap().1,
            "https://www.mediafire.com/folder/abc123"
        );
        // Un archivo suelto no es una carpeta.
        assert!(parse_folder("https://www.mediafire.com/file/abc/peli.mkv/file").is_err());
        assert!(parse_folder("https://www.mediafire.com/folder/").is_err());
    }

    #[test]
    fn construye_los_enlaces_de_mediafire() {
        assert_eq!(
            mediafire_file_url("abc123", "Serie S01E01.mkv"),
            "https://www.mediafire.com/file/abc123/Serie%20S01E01.mkv/file"
        );
        assert_eq!(
            mediafire_folder_url("abc123"),
            "https://www.mediafire.com/folder/abc123"
        );
    }

    #[test]
    fn lee_la_pagina_de_archivos_con_paginacion() {
        let json = serde_json::json!({
            "response": {
                "result": "Success",
                "folder_content": {
                    "content_type": "files",
                    "chunk": 1,
                    "more_chunks": "yes",
                    "files": [
                        { "quickkey": "k1", "filename": "Serie.S01E01.1080p.mkv", "size": "4120000000" },
                        { "quickkey": "k2", "filename": "Serie.S01E02.1080p.mkv", "size": 4050000000u64 }
                    ]
                }
            }
        });
        let page = parse_mediafire_page(&json, "files").unwrap();
        assert!(page.more);
        assert_eq!(page.files.len(), 2);
        assert_eq!(page.files[0].url, "https://www.mediafire.com/file/k1/Serie.S01E01.1080p.mkv/file");
        assert_eq!(page.files[0].size_bytes, 4_120_000_000);
        assert_eq!(page.files[1].size_bytes, 4_050_000_000);
    }

    #[test]
    fn lee_la_pagina_de_subcarpetas() {
        // La API real usa `folderkey`; `folder_key` se acepta por tolerancia.
        let json = serde_json::json!({
            "response": {
                "result": "Success",
                "folder_content": {
                    "content_type": "folders",
                    "more_chunks": "no",
                    "folders": [
                        { "folderkey": "f1", "name": "Temporada 1", "file_count": "10" },
                        { "folder_key": "f2", "name": "Temporada 2", "file_count": 8 }
                    ]
                }
            }
        });
        let page = parse_mediafire_page(&json, "folders").unwrap();
        assert!(!page.more);
        assert_eq!(page.folders.len(), 2);
        assert_eq!(page.folders[0].name, "Temporada 1");
        assert_eq!(page.folders[0].file_count, 10);
        assert_eq!(page.folders[1].file_count, 8);
        assert_eq!(page.folders[1].url, "https://www.mediafire.com/folder/f2");
    }

    #[test]
    fn una_carpeta_vacia_o_con_error_no_revienta() {
        let empty = serde_json::json!({ "response": { "result": "Success" } });
        let page = parse_mediafire_page(&empty, "files").unwrap();
        assert!(page.files.is_empty() && !page.more);

        let error = serde_json::json!({
            "response": { "result": "Error", "message": "Folder not found" }
        });
        assert!(parse_mediafire_page(&error, "files").is_err());
    }

    #[test]
    fn las_temporadas_salen_ordenadas_en_el_json() {
        let files = vec![
            FolderFile { url: "u2".into(), name: "S02E01.mkv".into(), size_bytes: 1 },
            FolderFile { url: "u1".into(), name: "S01E10.mkv".into(), size_bytes: 1 },
        ];
        let (seasons, _) = group_by_season(files);
        let json = serde_json::to_value(&seasons).unwrap();
        assert_eq!(json["1"][0]["episode"], 10);
        assert_eq!(json["2"][0]["season"], 2);
    }

    /// Prueba manual contra una carpeta pública real:
    /// `$env:ONE_FICHIER_FOLDER_URL="https://1fichier.com/dir/…"`
    /// `cargo test importa_una_carpeta_real -- --ignored --nocapture`
    ///
    /// Con `$env:IMPORT_KIND="movies"` se importa en modo películas.
    #[tokio::test]
    #[ignore = "llama a 1fichier.com; requiere ONE_FICHIER_FOLDER_URL"]
    async fn importa_una_carpeta_real() {
        let url = std::env::var("ONE_FICHIER_FOLDER_URL").expect("falta ONE_FICHIER_FOLDER_URL");
        let kind = MediaKind::from_id(std::env::var("IMPORT_KIND").ok().as_deref());
        let folder = import(&url, 1, kind).await.expect("importar carpeta");
        println!(
            "{} · {} fuentes ({} archivos descartados)",
            folder.kind, folder.total, folder.skipped
        );
        if folder.kind == MediaKind::Movies.id() {
            for movie in &folder.files {
                println!("  {} · {}", movie.name, movie.size_label);
            }
            assert!(!folder.files.is_empty());
            return;
        }
        for (season, episodes) in &folder.seasons {
            println!(
                "T{season}: {} episodios · E{:?} · {}",
                episodes.len(),
                episodes.first().map(|episode| episode.episode),
                episodes.first().map(|episode| episode.file.size_label.as_str()).unwrap_or("—")
            );
        }
        assert!(folder.total > 0);
        let keys: Vec<u32> = folder.seasons.keys().copied().collect();
        assert!(keys.windows(2).all(|pair| pair[0] < pair[1]));
    }

    /// Prueba manual contra una carpeta pública real:
    /// `$env:MEDIAFIRE_FOLDER_URL="https://www.mediafire.com/folder/…"`
    /// `cargo test importa_una_carpeta_de_mediafire -- --ignored --nocapture`
    ///
    /// Con `$env:IMPORT_KIND="movies"` se importa en modo películas.
    #[tokio::test]
    #[ignore = "llama a mediafire.com; requiere MEDIAFIRE_FOLDER_URL"]
    async fn importa_una_carpeta_de_mediafire() {
        let url = std::env::var("MEDIAFIRE_FOLDER_URL").expect("falta MEDIAFIRE_FOLDER_URL");
        let kind = MediaKind::from_id(std::env::var("IMPORT_KIND").ok().as_deref());
        let folder = import(&url, 1, kind).await.expect("importar carpeta");
        println!("sitio: {} · kind: {} · url: {}", folder.site, folder.kind, folder.url);
        if !folder.subfolders.is_empty() {
            println!("{} subcarpetas:", folder.subfolders.len());
            for subfolder in &folder.subfolders {
                println!(
                    "  {} · {} archivos · {}",
                    subfolder.name, subfolder.file_count, subfolder.url
                );
            }
            return;
        }
        println!(
            "{} fuentes ({} archivos descartados)",
            folder.total, folder.skipped
        );
        if folder.kind == MediaKind::Movies.id() {
            for movie in &folder.files {
                println!("  {} · {} · {}", movie.name, movie.size_label, movie.quality);
            }
            assert!(!folder.files.is_empty());
            assert!(folder.seasons.is_empty());
            assert!(folder
                .files
                .iter()
                .all(|movie| movie.url.starts_with("https://www.mediafire.com/file/")));
            return;
        }
        for (season, episodes) in &folder.seasons {
            println!("T{season}: {} episodios", episodes.len());
        }
        assert!(folder.total > 0);
        assert!(folder
            .seasons
            .values()
            .flatten()
            .all(|episode| episode.file.url.starts_with("https://www.mediafire.com/file/")));
    }
}

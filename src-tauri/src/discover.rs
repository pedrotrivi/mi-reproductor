//! Buscar fuentes por título y resolverlas con TorBox.
//!
//! TorBox no tiene buscador por título (su API solo trabaja con magnets que ya
//! tienes), así que la cadena es:
//!
//! ```text
//! título → TMDB (id de IMDb) → addons (hashes públicos)
//!        → nube de la cuenta (TorBox / AllDebrid, ya terminados)
//!        → TorBox y AllDebrid checkcached (qué está listo)
//!        → resolve: TorBox en caché, si no AllDebrid en caché,
//!          y solo si se pide descarga explícita, alta en TorBox
//! ```
//!
//! Aquí viven las dos mitades: `find` devuelve candidatos ya marcados como
//! cacheados, y `resolve` convierte un hash en un enlace reproducible. Las
//! claves (TMDB, TorBox y AllDebrid) las inyecta `main.rs` desde el
//! Credential Manager; nunca viajan al webview.

use crate::debrid;
use crate::tmdb;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Proveedores españoles. `language=spanish` se queda aquí: este addon ya está acotado a España.
const TORRENTIO_ES: &str = "https://torrentio.strem.fun/providers=mejortorrent,wolfmax4k,cinecalidad,nyaasi,dontorrent,elitetorrent|sort=qualitysize|language=spanish";
/// Torrentio general, sin filtro de idioma: `classify_audio` puntúa el castellano que el índice no etiqueta.
const TORRENTIO: &str = "https://torrentio.strem.fun/sort=qualitysize";
const PEERFLIX: &str = "https://addon.peerflix.mov";
const COMET_HOST: &str = "https://comet.elfhosted.com";
const TORZ_HOST: &str = "https://stremthru.elfhosted.com/stremio/torz";
const MEDIAFUSION_PUBLIC: &str = "https://mediafusion.elfhosted.com";
const AGENT: &str = "Nebula/0.1";
const MAX_TITLES: usize = 8;
/// Tope de LAT/VO antes de la caché. ES y MULTI no entran en este recorte.
const MAX_CANDIDATES: usize = 200;
/// Cupo de castellano y multi-audio por resolución, aplicado tras ordenar.
const ES_MULTI_PER_QUALITY: usize = 6;
/// Cupo de latino y versión original por resolución.
const OTHER_PER_QUALITY: usize = 2;
/// Origen que va por delante en el panel (PeLis: castellano de España).
const PREFERRED_ORIGIN: &str = "PELIS";
/// Huecos guardados en cada resolución para el origen preferido.
///
/// Sin reserva, el cupo de castellano (6) se llena con los addons que van
/// primero por seeders y PeLis no llega a verse nunca.
const PREFERRED_PER_QUALITY: usize = 2;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoverOptions {
    /// Título a buscar ("Los Vengadores").
    pub query: String,
    #[serde(default)]
    pub year: Option<u32>,
    /// `auto`, `movie` o `tv`.
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub season: Option<u32>,
    #[serde(default)]
    pub episode: Option<u32>,
    /// `any`, `castellano`, `latino` o `vo`.
    #[serde(default)]
    pub audio: Option<String>,
    #[serde(default)]
    pub min_seeders: Option<u32>,
    #[serde(default)]
    pub max_gb: Option<f64>,
    /// Cuántos candidatos devolver (por defecto 12).
    #[serde(default)]
    pub limit: Option<usize>,
    /// Ignora la caché en disco de addons y vuelve a consultar la red.
    #[serde(default)]
    pub force_refresh: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredTitle {
    pub tmdb_id: u64,
    pub imdb_id: String,
    /// `movie` o `tv`.
    pub kind: String,
    pub name: String,
    pub year: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceCandidate {
    pub info_hash: String,
    pub title: String,
    pub quality: String,
    /// `ES`, `LAT`, `MULTI` o `VO`.
    pub audio: String,
    pub seeders: u32,
    pub size: String,
    pub size_bytes: u64,
    pub tracker: String,
    /// Ya está en la caché de TorBox: se reproduce al instante.
    pub cached: bool,
    /// El nombre del release es ese episodio concreto (no un pack).
    pub episode_match: bool,
    /// Pack de temporada (`S01`, `Temporada 1`, `Complete`…), no un capítulo suelto.
    #[serde(default)]
    pub is_pack: bool,
    /// Coincide con el idioma pedido en `audio`.
    pub audio_match: bool,
    /// Addon de origen: `TORRENTIO-ES`, `TORRENTIO`, `PEERFLIX`, `MEDIAFUSION`,
    /// `ZILEAN`, el nombre de un addon extra, `TorBox Cloud` o `AllDebrid Cloud`.
    #[serde(default)]
    pub origin: String,
    /// URL directa de MediaFusion (`/playback/...`) cuando no hay infoHash.
    #[serde(default)]
    pub direct_url: String,
    /// `torrent`, `usenet` o `direct`.
    #[serde(default = "default_source_type")]
    pub source_type: String,
    /// `TORBOX`, `ALLDEBRID`, `DIRECT` o vacío si todavía no está en ningún debrid.
    #[serde(default)]
    pub debrid: String,
    /// Enlace NZB cuando `source_type` es `usenet`.
    #[serde(default)]
    pub nzb_url: String,
}

fn default_source_type() -> String {
    "torrent".into()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoverReport {
    pub title: DiscoveredTitle,
    /// Alternativas que devolvió TMDB (por si el usuario busca otra).
    pub alternatives: Vec<DiscoveredTitle>,
    pub candidates: Vec<SourceCandidate>,
    /// Cuántos de los candidatos están en caché.
    pub cached: usize,
    /// Preferencia de audio aplicada.
    pub audio: String,
}

// ---------------------------------------------------------------------------
// Entrada pública
// ---------------------------------------------------------------------------

/// Busca por título y devuelve los torrents ordenados por utilidad.
pub async fn find(
    tmdb_key: &str,
    torbox_key: &str,
    options: DiscoverOptions,
    mediafusion_url: Option<&str>,
    alldebrid_key: Option<&str>,
    zilean_url: Option<&str>,
    addons: &[StreamAddon],
    cache_dir: Option<&std::path::Path>,
    newznab: Option<(&str, &str)>,
    active_debrid: Option<&str>,
) -> Result<DiscoverReport, String> {
    let query = options.query.trim().to_string();
    if query.is_empty() {
        return Err("indica un título para buscar".into());
    }
    let audio = AudioPreference::from_id(options.audio.as_deref());
    let kind = Kind::from_id(options.kind.as_deref());
    let kind = match (kind, options.season) {
        (Kind::Auto, Some(_)) => Kind::Tv,
        (kind, _) => kind,
    };
    if options.season.is_some() != options.episode.is_some() {
        return Err("para series indica temporada y episodio (o ninguno de los dos)".into());
    }

    let titles = search_titles(tmdb_key, &query, options.year, kind).await?;
    let mut titles = titles;
    if titles.is_empty() {
        return Err(format!("TMDB no encontró «{query}»"));
    }
    let title = titles.remove(0);
    if title.imdb_id.is_empty() {
        return Err(format!("«{}» no tiene id de IMDb en TMDB", title.name));
    }

    let streams_task = streams(
        &title.imdb_id,
        options.season,
        options.episode,
        audio,
        mediafusion_url,
        zilean_url,
        addons,
        options.force_refresh.unwrap_or(false),
        cache_dir,
        newznab,
        Some(torbox_key).filter(|key| !key.trim().is_empty()),
        alldebrid_key,
        active_debrid,
    );
    let cloud_task = cloud_candidates(
        tmdb_key,
        torbox_key,
        alldebrid_key,
        &title,
        options.season,
        options.episode,
        audio,
    );
    let (streams_result, cloud) = tokio::join!(streams_task, cloud_task);
    let mut candidates = match streams_result {
        Ok(rows) => rows,
        Err(err) if cloud.is_empty() => return Err(err),
        Err(_) => Vec::new(),
    };
    candidates.retain(|candidate| {
        options.min_seeders.map_or(true, |min| candidate.seeders >= min)
            && options.max_gb.map_or(true, |max| {
                candidate.size_bytes == 0 || candidate.size_bytes as f64 <= max * 1024f64.powi(3)
            })
    });
    dedupe(&mut candidates);
    drop_peerflix_vo(&mut candidates, audio);
    if candidates.is_empty() && cloud.is_empty() {
        return Err("ningún addon devolvió torrents utilizables con esos filtros".into());
    }
    candidates = cap_before_cache(candidates);

    let torrent_hashes: Vec<String> = candidates
        .iter()
        .filter(|item| item.source_type != "usenet" && is_info_hash(&item.info_hash))
        .map(|item| item.info_hash.clone())
        .collect();
    let usenet_hashes: Vec<String> = candidates
        .iter()
        .filter(|item| item.source_type == "usenet" && !item.info_hash.is_empty())
        .map(|item| item.info_hash.clone())
        .collect();
    // Un fallo de caché no debe tumbar la búsqueda: el castellano se lista igual.
    let torbox_cached = debrid::torbox_cached_hashes(torbox_key, &torrent_hashes)
        .await
        .unwrap_or_default();
    let mut alldebrid_cached = Vec::new();
    if let Some(key) = alldebrid_key {
        if let Ok(extra) = debrid::alldebrid_cached_hashes(key, &torrent_hashes).await {
            alldebrid_cached = extra;
        }
    }
    let usenet_cached = debrid::torbox_usenet_cached_hashes(torbox_key, &usenet_hashes)
        .await
        .unwrap_or_default();
    for candidate in &mut candidates {
        let hash = candidate.info_hash.to_ascii_lowercase();
        if candidate.source_type == "usenet" {
            candidate.cached = usenet_cached.iter().any(|item| item.eq_ignore_ascii_case(&hash));
            candidate.debrid = if candidate.cached { "TORBOX".into() } else { String::new() };
        } else if candidate.debrid == "DIRECT" {
            candidate.cached = true;
        } else {
            let on_torbox = torbox_cached.iter().any(|item| item.eq_ignore_ascii_case(&hash));
            let on_alldebrid = alldebrid_cached.iter().any(|item| item.eq_ignore_ascii_case(&hash));
            candidate.cached = on_torbox || on_alldebrid;
            candidate.debrid = if on_torbox {
                "TORBOX".into()
            } else if on_alldebrid {
                "ALLDEBRID".into()
            } else {
                String::new()
            };
        }
    }

    candidates.sort_by(|a, b| rank(b).cmp(&rank(a)));
    let candidates = if candidates.is_empty() {
        Vec::new()
    } else {
        let limit = options.limit.unwrap_or(12).clamp(1, candidates.len());
        diversify(candidates, limit)
    };
    let candidates = prepend_cloud(cloud, candidates);
    let candidates = hoist_preferred(candidates);
    if candidates.is_empty() {
        return Err("ningún addon devolvió torrents utilizables con esos filtros".into());
    }
    let cached_count = candidates.iter().filter(|candidate| candidate.cached).count();

    Ok(DiscoverReport {
        title,
        alternatives: titles,
        candidates,
        cached: cached_count,
        audio: audio.id().to_string(),
    })
}

/// Convierte un hash (o un magnet) en un enlace de reproducción.
///
/// Orden: caché de TorBox, caché de AllDebrid (si hay clave) y, solo cuando
/// `only_cached` es falso, alta del torrent en TorBox. `season` y `episode`
/// eligen el vídeo de un pack; sin ellos se queda el archivo más grande.
pub async fn resolve(
    torbox_key: &str,
    info_hash: &str,
    only_cached: bool,
    notify: &mut (dyn FnMut(&str) + Send),
    alldebrid_key: Option<&str>,
    season: Option<u32>,
    episode: Option<u32>,
    nzb_url: Option<&str>,
) -> Result<(debrid::ResolvedStream, debrid::Provider), String> {
    if let Some(nzb) = nzb_url.map(str::trim).filter(|url| !url.is_empty()) {
        let stream = debrid::torbox_resolve_usenet(torbox_key, nzb, only_cached, notify, season, episode).await?;
        return Ok((stream, debrid::Provider::TorBox));
    }
    let hash = normalise_hash(info_hash)?;
    let magnet = format!("magnet:?xt=urn:btih:{hash}");
    let alldebrid_key = alldebrid_key.map(str::trim).filter(|key| !key.is_empty());

    match debrid::torbox_resolve(torbox_key, &magnet, true, notify, season, episode).await {
        Ok(stream) => return Ok((stream, debrid::Provider::TorBox)),
        Err(err) => notify(&format!("TorBox no lo tiene en caché ({err})")),
    }

    let mut alldebrid_err = None;
    if let Some(key) = alldebrid_key {
        match debrid::alldebrid_resolve_cached(key, &magnet, notify, season, episode).await {
            Ok(stream) => return Ok((stream, debrid::Provider::AllDebrid)),
            Err(err) => {
                notify(&format!("AllDebrid: {err}"));
                alldebrid_err = Some(err);
            }
        }
    }

    if !only_cached {
        let stream = debrid::torbox_resolve(torbox_key, &magnet, false, notify, season, episode).await?;
        return Ok((stream, debrid::Provider::TorBox));
    }

    Err(match alldebrid_err {
        Some(err) => format!("ni TorBox ni AllDebrid lo tienen en caché ({err})"),
        None => "el torrent no está en caché en TorBox: no se añade ni se descarga".into(),
    })
}

/// Acepta un hash de 40 hex o un magnet completo.
fn normalise_hash(value: &str) -> Result<String, String> {
    let text = value.trim();
    let hash = if text.to_ascii_lowercase().starts_with("magnet:") {
        let marker = "btih:";
        let start = text
            .to_ascii_lowercase()
            .find(marker)
            .map(|index| index + marker.len())
            .ok_or_else(|| "el magnet no lleva un hash btih".to_string())?;
        text[start..]
            .chars()
            .take_while(|ch| ch.is_ascii_alphanumeric())
            .collect::<String>()
    } else {
        text.to_string()
    };
    if hash.len() != 40 || !hash.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return Err("el hash del torrent no es válido (se esperan 40 caracteres hex)".into());
    }
    Ok(hash.to_ascii_lowercase())
}

/// Con preferencia castellano, un VO de Peerflix no entra en el ranking.
fn drop_peerflix_vo(candidates: &mut Vec<SourceCandidate>, audio: AudioPreference) {
    if audio != AudioPreference::Castellano {
        return;
    }
    candidates.retain(|candidate| !(candidate.origin == "PEERFLIX" && candidate.audio == "VO"));
}

/// Coloca las filas del origen preferido (PeLis) al principio.
///
/// El panel enseña un número corto de candidatos y este addon es el que el
/// usuario quiere ver primero: si queda detrás de la nube o de los addons con
/// más seeders, en la práctica no se ve.
fn hoist_preferred(candidates: Vec<SourceCandidate>) -> Vec<SourceCandidate> {
    let (preferred, rest): (Vec<_>, Vec<_>) = candidates
        .into_iter()
        .partition(|candidate| candidate.origin.eq_ignore_ascii_case(PREFERRED_ORIGIN));
    preferred.into_iter().chain(rest).collect()
}

/// La nube va delante y oculta el addon que sirve el mismo archivo.
///
/// Antes se comparaba solo `infoHash`: un enlace `/play/` del mismo release
/// (sin hash) seguía saliendo debajo aunque ya estuviera en el debrid.
fn prepend_cloud(cloud: Vec<SourceCandidate>, rest: Vec<SourceCandidate>) -> Vec<SourceCandidate> {
    let mut out: Vec<SourceCandidate> = Vec::new();
    for candidate in cloud.into_iter().chain(rest) {
        if out.iter().any(|item| same_file(item, &candidate)) {
            continue;
        }
        out.push(candidate);
    }
    out
}

async fn cloud_candidates(
    tmdb_key: &str,
    torbox_key: &str,
    alldebrid_key: Option<&str>,
    title: &DiscoveredTitle,
    season: Option<u32>,
    episode: Option<u32>,
    audio: AudioPreference,
) -> Vec<SourceCandidate> {
    let aliases = title_aliases(tmdb_key, title).await;
    let year = if title.kind == "movie" {
        title.year.get(..4).and_then(|text| text.parse::<u32>().ok())
    } else {
        None
    };
    let (torbox, alldebrid) = tokio::join!(debrid::torbox_cloud(torbox_key), async {
        match alldebrid_key.map(str::trim).filter(|key| !key.is_empty()) {
            Some(key) => debrid::alldebrid_cloud(key).await,
            None => Ok(Vec::new()),
        }
    });
    let mut items = torbox.unwrap_or_default();
    if let Ok(extra) = alldebrid {
        items.extend(extra);
    }
    items
        .into_iter()
        .filter(|item| cloud_item_matches(item, &aliases, season, episode, year))
        .map(|item| cloud_candidate(item, season, episode, audio))
        .collect()
}

async fn title_aliases(tmdb_key: &str, title: &DiscoveredTitle) -> Vec<String> {
    let mut names = vec![title.name.clone()];
    let path = format!("/{}/{}", title.kind, title.tmdb_id);
    let Ok(value) = tmdb::request(
        &path,
        &[("append_to_response".to_string(), "alternative_titles".to_string())],
        tmdb_key,
    )
    .await
    else {
        return unique_names(names);
    };
    if let Some(original) = value["original_title"].as_str().or_else(|| value["original_name"].as_str()) {
        names.push(original.to_string());
    }
    let alt = &value["alternative_titles"];
    if let Some(list) = alt["titles"].as_array().or_else(|| alt["results"].as_array()) {
        for item in list {
            if let Some(name) = item["title"].as_str().or_else(|| item["name"].as_str()) {
                names.push(name.to_string());
            }
        }
    }
    unique_names(names)
}

fn unique_names(names: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for name in names {
        let trimmed = name.trim().to_string();
        if spaced_lower(&trimmed).chars().count() < 3 {
            continue;
        }
        if out.iter().any(|existing: &String| existing.eq_ignore_ascii_case(&trimmed)) {
            continue;
        }
        out.push(trimmed);
    }
    out
}

fn cloud_blob(item: &debrid::CloudItem) -> String {
    let mut blob = item.name.clone();
    for file in &item.files {
        blob.push(' ');
        blob.push_str(file);
    }
    blob
}

/// Palabras que, justo detrás del título, apuntan a otra película de la saga.
const SEQUEL_WORDS: &[&str] = &[
    "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "part", "parte", "chapter", "capitulo",
    "vs", "versus", "contra", "returns", "reloaded", "requiem", "resurrection",
];

fn year_token(word: &str) -> Option<u32> {
    if word.len() != 4 {
        return None;
    }
    word.parse::<u32>().ok().filter(|year| (1900..=2099).contains(year))
}

/// El alias aparece como palabras completas, no le sigue una secuela
/// («2», «II», «vs»…) y el primer año del nombre no se aleja del de TMDB.
fn names_title(text: &str, aliases: &[String], year: Option<u32>) -> bool {
    let hay = format!(" {} ", fold_title(text));
    aliases.iter().any(|alias| {
        let needle = fold_title(alias);
        // Un alias japonés con año se queda en «2008» al plegarlo: sin letras no es un título.
        if needle.chars().filter(|ch| ch.is_ascii_alphabetic()).count() < 3 {
            return false;
        }
        let padded = format!(" {needle} ");
        let mut from = 0;
        while let Some(pos) = hay[from..].find(&padded) {
            let start = from + pos;
            if same_release(&hay[start + padded.len() - 1..], year) {
                return true;
            }
            from = start + 1;
        }
        false
    })
}

fn same_release(rest: &str, year: Option<u32>) -> bool {
    if let Some(next) = rest.split_whitespace().next() {
        if SEQUEL_WORDS.contains(&next) {
            return false;
        }
        if year_token(next).is_none() && next.parse::<u32>().map_or(false, |number| number > 1 && number < 100) {
            return false;
        }
    }
    let Some(year) = year else {
        return true;
    };
    match rest.split_whitespace().find_map(year_token) {
        Some(found) => found.abs_diff(year) <= 1,
        None => true,
    }
}

/// En películas solo cuenta el nombre del torrent: en un pack se reproduciría
/// el archivo más grande, que puede ser otra película.
fn cloud_item_matches(
    item: &debrid::CloudItem,
    aliases: &[String],
    season: Option<u32>,
    episode: Option<u32>,
    year: Option<u32>,
) -> bool {
    let check_files = season.is_some() || item.name.trim().is_empty();
    let named = names_title(&item.name, aliases, year)
        || (check_files && item.files.iter().any(|file| names_title(file, aliases, year)));
    if !named {
        return false;
    }
    match (season, episode) {
        (Some(season), Some(episode)) => episode_match(&cloud_blob(item), season, episode),
        _ => true,
    }
}

fn cloud_origin(provider: debrid::Provider) -> &'static str {
    match provider {
        debrid::Provider::TorBox => "TorBox Cloud",
        debrid::Provider::AllDebrid => "AllDebrid Cloud",
        debrid::Provider::RealDebrid => "CLOUD",
    }
}

fn cloud_candidate(
    item: debrid::CloudItem,
    season: Option<u32>,
    episode: Option<u32>,
    audio: AudioPreference,
) -> SourceCandidate {
    let blob = cloud_blob(&item);
    let flags = classify_audio(&blob, "");
    let quality = quality_of(&blob).to_string();
    let (episode_hit, is_pack) = classify_release(&blob, season, episode);
    let title = if item.name.is_empty() { blob } else { item.name };
    SourceCandidate {
        info_hash: item.hash,
        title,
        quality,
        audio: audio_label(flags).to_string(),
        seeders: 0,
        size: format_bytes(item.size),
        size_bytes: item.size,
        tracker: item.provider.label().to_string(),
        cached: true,
        episode_match: episode_hit,
        is_pack,
        audio_match: audio.matches(flags),
        origin: cloud_origin(item.provider).to_string(),
        direct_url: String::new(),
        source_type: "torrent".into(),
        debrid: match item.provider {
            debrid::Provider::AllDebrid => "ALLDEBRID",
            debrid::Provider::TorBox => "TORBOX",
            debrid::Provider::RealDebrid => "DIRECT",
        }
        .into(),
        nzb_url: String::new(),
    }
}

fn format_bytes(size: u64) -> String {
    if size == 0 {
        return "—".into();
    }
    let gb = 1024.0 * 1024.0 * 1024.0;
    let mb = 1024.0 * 1024.0;
    if size as f64 >= gb {
        format!("{} GB", trim_float(size as f64 / gb))
    } else {
        format!("{} MB", trim_float(size as f64 / mb))
    }
}

// ---------------------------------------------------------------------------
// TMDB
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Auto,
    Movie,
    Tv,
}

impl Kind {
    fn from_id(id: Option<&str>) -> Self {
        match id.unwrap_or("auto").trim().to_ascii_lowercase().as_str() {
            "movie" => Kind::Movie,
            "tv" => Kind::Tv,
            _ => Kind::Auto,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Kind::Auto => "auto",
            Kind::Movie => "movie",
            Kind::Tv => "tv",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AudioPreference {
    Any,
    Castellano,
    Latino,
    Vo,
}

impl AudioPreference {
    fn from_id(id: Option<&str>) -> Self {
        match id.unwrap_or("any").trim().to_ascii_lowercase().as_str() {
            "castellano" | "es" | "spanish" => AudioPreference::Castellano,
            "latino" | "lat" => AudioPreference::Latino,
            "vo" | "vose" => AudioPreference::Vo,
            _ => AudioPreference::Any,
        }
    }

    fn id(self) -> &'static str {
        match self {
            AudioPreference::Any => "any",
            AudioPreference::Castellano => "castellano",
            AudioPreference::Latino => "latino",
            AudioPreference::Vo => "vo",
        }
    }
}

/// Variantes del título: la original y sin artículo inicial, que es la que
/// convierte «Los Vengadores» en «Vengadores» (el título de la película de 2012).
fn query_variants(query: &str) -> Vec<String> {
    let mut variants = vec![query.to_string()];
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.len() > 1 {
        let first = words[0].to_lowercase();
        if ["los", "las", "el", "la", "the", "le", "les", "il", "gli"].contains(&first.as_str()) {
            variants.push(words[1..].join(" "));
        }
    }
    variants
}

async fn search_titles(
    tmdb_key: &str,
    query: &str,
    year: Option<u32>,
    kind: Kind,
) -> Result<Vec<DiscoveredTitle>, String> {
    let mut rows: Vec<serde_json::Value> = Vec::new();
    let mut seen: Vec<(String, u64)> = Vec::new();

    for variant in query_variants(query) {
        let path = match kind {
            Kind::Movie => "/search/movie",
            Kind::Tv => "/search/tv",
            Kind::Auto => "/search/multi",
        };
        let params = vec![("query".to_string(), variant)];
        let value = match tmdb::request(path, &params, tmdb_key).await {
            Ok(value) => value,
            // Una variante sin resultados no debe romper la búsqueda entera.
            Err(err) if err.contains("404") => continue,
            Err(err) => return Err(err),
        };
        for mut row in value["results"].as_array().cloned().unwrap_or_default() {
            let row_kind = row["media_type"]
                .as_str()
                .filter(|value| *value == "movie" || *value == "tv")
                .map(str::to_string)
                .unwrap_or_else(|| match kind {
                    Kind::Movie => "movie".to_string(),
                    Kind::Tv => "tv".to_string(),
                    Kind::Auto => String::new(),
                });
            if row_kind.is_empty() {
                continue;
            }
            let Some(id) = row["id"].as_u64() else { continue };
            let key = (row_kind.clone(), id);
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            // `/search/movie` y `/search/tv` no traen `media_type`: se fija aquí
            // para no confundir el endpoint de `external_ids` más abajo.
            row["media_type"] = serde_json::Value::String(row_kind);
            rows.push(row);
        }
    }

    rows.sort_by(|a, b| {
        score_row(b, query, year, kind)
            .partial_cmp(&score_row(a, query, year, kind))
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut titles = Vec::new();
    let mut last_error: Option<String> = None;
    for row in rows.into_iter().take(MAX_TITLES) {
        let row_kind = row["media_type"].as_str().unwrap_or("movie");
        let Some(id) = row["id"].as_u64() else { continue };
        let external = match tmdb::request(
            &format!("/{row_kind}/{id}/external_ids"),
            &[],
            tmdb_key,
        )
        .await
        {
            Ok(value) => value,
            Err(err) => {
                last_error = Some(err);
                continue;
            }
        };
        let imdb_id = external["imdb_id"].as_str().unwrap_or("").trim().to_string();
        if imdb_id.is_empty() {
            continue;
        }
        let date = row["release_date"]
            .as_str()
            .or_else(|| row["first_air_date"].as_str())
            .unwrap_or("");
        titles.push(DiscoveredTitle {
            tmdb_id: id,
            imdb_id,
            kind: row_kind.to_string(),
            name: row["title"]
                .as_str()
                .or_else(|| row["name"].as_str())
                .unwrap_or("")
                .to_string(),
            year: date.chars().take(4).collect(),
        });
    }
    if titles.is_empty() {
        return Err(match last_error {
            Some(err) => format!("no pude resolver el id de IMDb de «{query}»: {err}"),
            None => format!("TMDB no devolvió un id de IMDb para «{query}»"),
        });
    }
    Ok(titles)
}

/// Cuánto se parece una fila de TMDB a lo que pidió el usuario.
fn score_row(row: &serde_json::Value, query: &str, year: Option<u32>, kind: Kind) -> f64 {
    let row_kind = row["media_type"].as_str().unwrap_or("");
    let name = row["title"]
        .as_str()
        .or_else(|| row["name"].as_str())
        .unwrap_or("")
        .to_lowercase();
    let date = row["release_date"]
        .as_str()
        .or_else(|| row["first_air_date"].as_str())
        .unwrap_or("");
    let row_year: Option<u32> = date.chars().take(4).collect::<String>().parse().ok();
    let popularity = row["popularity"].as_f64().unwrap_or(0.0).min(200.0);

    let mut score = popularity / 100.0;
    if name.contains(&query.to_lowercase()) {
        score += 2.0;
    }
    score += match kind {
        Kind::Auto => {
            if row_kind == "movie" {
                1.0
            } else {
                0.0
            }
        }
        Kind::Movie | Kind::Tv => {
            let wanted = kind.id();
            if row_kind == wanted {
                4.0
            } else {
                -4.0
            }
        }
    };
    if let (Some(wanted), Some(found)) = (year, row_year) {
        let difference = wanted.abs_diff(found);
        score += if difference == 0 {
            6.0
        } else if difference == 1 {
            3.0
        } else {
            -(difference.min(20) as f64) * 0.5
        };
    }
    score
}

// ---------------------------------------------------------------------------
// Torrentio
// ---------------------------------------------------------------------------

fn stream_path(imdb_id: &str, season: Option<u32>, episode: Option<u32>) -> String {
    match (season, episode) {
        (Some(season), Some(episode)) => {
            format!("/stream/series/{imdb_id}:{season}:{episode}.json")
        }
        _ => format!("/stream/movie/{imdb_id}.json"),
    }
}

/// Addon generado en memoria a partir de las claves de debrid. La URL no se guarda ni se enseña.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoAddon {
    pub name: String,
    pub url: String,
}

/// Construye Comet, Torz y, si hace falta, MediaFusion público. Sin claves no hay Comet ni Torz.
///
/// Comet usa el debrid activo (`torbox` o `alldebrid`). Si hay las dos claves, Torz manda las dos.
/// `languages.preferred` es `["es"]`: Comet no acepta `languages` como lista suelta.
pub fn build_auto_stremio_addons(
    torbox_key: Option<&str>,
    alldebrid_key: Option<&str>,
    active_debrid: Option<&str>,
    include_public_mediafusion: bool,
) -> Vec<AutoAddon> {
    let torbox = present(torbox_key);
    let alldebrid = present(alldebrid_key);
    let mut out = Vec::new();
    if let Some((service, key)) = comet_service(torbox, alldebrid, active_debrid) {
        let config = serde_json::json!({
            "maxResultsPerResolution": 0,
            "maxSize": 0,
            "cachedOnly": false,
            "removeTrash": true,
            "resultFormat": ["title", "metadata", "size", "languages"],
            "debridService": service,
            "debridApiKey": key,
            "debridStreamProxyPassword": "",
            "languages": { "required": [], "exclude": [], "preferred": ["es"] },
            "resolutions": {},
            "options": {
                "remove_ranks_under": -10_000_000_000_i64,
                "allow_english_in_languages": false,
                "remove_unknown_languages": false
            }
        });
        out.push(AutoAddon {
            name: "COMET".into(),
            url: format!("{COMET_HOST}/{}", base64_url(&config.to_string())),
        });
    }
    let mut stores = Vec::new();
    if let Some(key) = torbox {
        stores.push(serde_json::json!({ "c": "tb", "t": key }));
    }
    if let Some(key) = alldebrid {
        stores.push(serde_json::json!({ "c": "ad", "t": key }));
    }
    if !stores.is_empty() {
        // StremThru rechaza con HTTP 500 un config que solo trae `stores`.
        // El orden es el del formulario: indexers, stores, cached.
        let stores_json = serde_json::Value::Array(stores).to_string();
        let config = format!("{{\"indexers\":null,\"stores\":{stores_json},\"cached\":false}}");
        out.push(AutoAddon {
            name: "TORZ".into(),
            url: format!("{TORZ_HOST}/{}", base64_url(&config)),
        });
    }
    if include_public_mediafusion {
        out.push(AutoAddon { name: "MEDIAFUSION".into(), url: MEDIAFUSION_PUBLIC.into() });
    }
    out
}

fn present(key: Option<&str>) -> Option<&str> {
    key.map(str::trim).filter(|key| !key.is_empty())
}

fn comet_service<'a>(torbox: Option<&'a str>, alldebrid: Option<&'a str>, active: Option<&str>) -> Option<(&'static str, &'a str)> {
    let active = active.unwrap_or("").trim().to_ascii_lowercase();
    match active.as_str() {
        "alldebrid" => alldebrid.map(|key| ("alldebrid", key)).or_else(|| torbox.map(|key| ("torbox", key))),
        "torbox" => torbox.map(|key| ("torbox", key)).or_else(|| alldebrid.map(|key| ("alldebrid", key))),
        _ => torbox.map(|key| ("torbox", key)).or_else(|| alldebrid.map(|key| ("alldebrid", key))),
    }
}

fn base64_url_decode(text: &str) -> Vec<u8> {
    fn val(byte: u8) -> Option<u8> {
        match byte {
            b'A'..=b'Z' => Some(byte - b'A'),
            b'a'..=b'z' => Some(byte - b'a' + 26),
            b'0'..=b'9' => Some(byte - b'0' + 52),
            b'-' => Some(62),
            b'_' => Some(63),
            _ => None,
        }
    }
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut index = 0;
    while index + 4 <= bytes.len() {
        let n = ((val(bytes[index]).unwrap() as u32) << 18)
            | ((val(bytes[index + 1]).unwrap() as u32) << 12)
            | ((val(bytes[index + 2]).unwrap() as u32) << 6)
            | val(bytes[index + 3]).unwrap() as u32;
        out.push((n >> 16) as u8);
        out.push((n >> 8) as u8);
        out.push(n as u8);
        index += 4;
    }
    let rest = &bytes[index..];
    if rest.len() == 2 {
        let n = ((val(rest[0]).unwrap() as u32) << 18) | ((val(rest[1]).unwrap() as u32) << 12);
        out.push((n >> 16) as u8);
    } else if rest.len() == 3 {
        let n = ((val(rest[0]).unwrap() as u32) << 18) | ((val(rest[1]).unwrap() as u32) << 12) | ((val(rest[2]).unwrap() as u32) << 6);
        out.push((n >> 16) as u8);
        out.push((n >> 8) as u8);
    }
    out
}

fn base64_url(text: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let bytes = text.as_bytes();
    let mut out = String::new();
    let mut index = 0;
    while index + 3 <= bytes.len() {
        let n = ((bytes[index] as u32) << 16) | ((bytes[index + 1] as u32) << 8) | bytes[index + 2] as u32;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(TABLE[((n >> 6) & 63) as usize] as char);
        out.push(TABLE[(n & 63) as usize] as char);
        index += 3;
    }
    let rest = bytes.len() - index;
    if rest == 1 {
        let n = (bytes[index] as u32) << 16;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
    } else if rest == 2 {
        let n = ((bytes[index] as u32) << 16) | ((bytes[index + 1] as u32) << 8);
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(TABLE[((n >> 6) & 63) as usize] as char);
    }
    out
}

async fn fetch_quiet(
    client: &reqwest::Client,
    url: &str,
    _name: &str,
    origin: &str,
    season: Option<u32>,
    episode: Option<u32>,
    audio: AudioPreference,
) -> Vec<SourceCandidate> {
    let response = match client.get(url).timeout(Duration::from_secs(6)).send().await {
        Ok(response) => response,
        Err(_) => return Vec::new(),
    };
    if !response.status().is_success() {
        return Vec::new();
    }
    let value = match response.json::<serde_json::Value>().await {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    let mut out = Vec::new();
    for stream in value["streams"].as_array().cloned().unwrap_or_default() {
        if let Some(candidate) = candidate_of(&stream, season, episode, audio, origin) {
            out.push(candidate);
        }
    }
    out
}

/// Addon Stremio extra, ya normalizado: `url` es la base, sin `/manifest.json` ni `/stream/…`.
#[derive(Debug, Clone)]
pub struct StreamAddon {
    pub name: String,
    pub url: String,
}

#[derive(Clone, Copy)]
enum CacheBucket {
    Episode,
    Pack,
}

async fn streams(
    imdb_id: &str,
    season: Option<u32>,
    episode: Option<u32>,
    audio: AudioPreference,
    mediafusion_url: Option<&str>,
    zilean_url: Option<&str>,
    addons: &[StreamAddon],
    force_refresh: bool,
    cache_dir: Option<&std::path::Path>,
    newznab: Option<(&str, &str)>,
    torbox_key: Option<&str>,
    alldebrid_key: Option<&str>,
    active_debrid: Option<&str>,
) -> Result<Vec<SourceCandidate>, String> {
    let zilean_base = zilean_url
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(crate::settings::normalize_stremio_base)
        .filter(|url| !url.is_empty());
    let pack_query = season.is_some() && episode.is_some() && zilean_base.is_some();
    let fingerprint = addons_fingerprint(addons, active_debrid);

    if let Some(dir) = cache_dir {
        purge_source_cache(dir);
    }
    let episode_path = cache_dir.map(|dir| cache_path(dir, imdb_id, season, episode, false));
    let pack_path = if pack_query {
        cache_dir.map(|dir| cache_path(dir, imdb_id, season, None, true))
    } else {
        None
    };
    let cached_episode = if force_refresh {
        None
    } else {
        episode_path.as_deref().and_then(|path| read_source_cache(path, &fingerprint))
    };
    let cached_packs = if force_refresh {
        None
    } else {
        pack_path.as_deref().and_then(|path| read_source_cache(path, &fingerprint))
    };
    let need_episode = cached_episode.is_none();
    let need_packs = pack_query && cached_packs.is_none();

    let mut episode_rows = Vec::new();
    let mut pack_rows = Vec::new();
    let mut errors = Vec::new();

    if need_episode || need_packs {
        let path = stream_path(imdb_id, season, episode);
        let client = reqwest::Client::builder()
            .user_agent(AGENT)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(40))
            .build()
            .map_err(|err| format!("no pude crear el cliente HTTP: {err}"))?;

        let mut tasks = tokio::task::JoinSet::new();
        if need_episode {
            let torrentio_es = format!("{TORRENTIO_ES}{path}");
            let torrentio = format!("{TORRENTIO}{path}");
            let peerflix = format!("{PEERFLIX}{path}");
            let manual_mediafusion = mediafusion_base(mediafusion_url);
            let auto = build_auto_stremio_addons(torbox_key, alldebrid_key, active_debrid, manual_mediafusion.is_none());
            tasks.spawn(tagged(CacheBucket::Episode, fetch_streams(client.clone(), torrentio_es, "Torrentio Español".into(), "TORRENTIO-ES".into(), season, episode, audio)));
            tasks.spawn(tagged(CacheBucket::Episode, fetch_streams(client.clone(), torrentio, "Torrentio".into(), "TORRENTIO".into(), season, episode, audio)));
            tasks.spawn(tagged(CacheBucket::Episode, fetch_streams(client.clone(), peerflix, "Peerflix".into(), "PEERFLIX".into(), season, episode, audio)));
            if let Some(base) = manual_mediafusion.clone() {
                tasks.spawn(tagged(CacheBucket::Episode, fetch_streams(client.clone(), format!("{base}{path}"), "MediaFusion".into(), "MEDIAFUSION".into(), season, episode, audio)));
            }
            for addon in &auto {
                let client = client.clone();
                let url = format!("{}{path}", addon.url.trim_end_matches('/'));
                let name = addon.name.clone();
                let origin = addon.name.clone();
                tasks.spawn(async move {
                    (CacheBucket::Episode, Ok(fetch_quiet(&client, &url, &name, &origin, season, episode, audio).await))
                });
            }
            if let Some(base) = zilean_base.clone() {
                let client = client.clone();
                let imdb_id = imdb_id.to_string();
                tasks.spawn(async move {
                    (CacheBucket::Episode, Ok(fetch_zilean_sources(&client, &base, &imdb_id, season, episode, audio).await))
                });
            }
            let mut seen = std::collections::HashSet::new();
            if let Some(base) = mediafusion_base(mediafusion_url) {
                seen.insert(base.to_ascii_lowercase());
            } else if auto.iter().any(|addon| addon.name == "MEDIAFUSION") {
                seen.insert(MEDIAFUSION_PUBLIC.to_ascii_lowercase());
            }
            for addon in addons {
                let base = crate::settings::normalize_stremio_base(&addon.url);
                if base.is_empty() || !seen.insert(base.to_ascii_lowercase()) {
                    continue;
                }
                let origin = addon_origin(&addon.name);
                let label = if addon.name.trim().is_empty() { origin.clone() } else { addon.name.trim().to_string() };
                tasks.spawn(tagged(
                    CacheBucket::Episode,
                    fetch_streams(client.clone(), format!("{base}{path}"), label, origin, season, episode, audio),
                ));
            }
            if let Some((base, key)) = newznab {
                let client = client.clone();
                let imdb_id = imdb_id.to_string();
                let base = base.to_string();
                let key = key.to_string();
                tasks.spawn(async move {
                    (
                        CacheBucket::Episode,
                        Ok(fetch_newznab(&client, &base, &key, &imdb_id, season, episode, audio).await),
                    )
                });
            }
        }
        if need_packs {
            if let (Some(base), Some(season_n)) = (zilean_base.clone(), season) {
                let client = client.clone();
                let imdb_id = imdb_id.to_string();
                tasks.spawn(async move {
                    (
                        CacheBucket::Pack,
                        Ok(fetch_zilean_packs(&client, &base, &imdb_id, season_n, episode, audio).await),
                    )
                });
            }
        }

        while let Some(joined) = tasks.join_next().await {
            match joined {
                Ok((CacheBucket::Episode, Ok(rows))) => episode_rows.extend(rows),
                Ok((CacheBucket::Pack, Ok(rows))) => pack_rows.extend(rows),
                Ok((_, Err(err))) => errors.push(err),
                Err(err) => errors.push(format!("un proveedor se interrumpió: {err}")),
            }
        }
        if need_episode && !episode_rows.is_empty() {
            if let Some(path) = episode_path.as_ref() {
                write_source_cache(path, &fingerprint, &episode_rows);
            }
        }
        if need_packs && !pack_rows.is_empty() {
            if let Some(path) = pack_path.as_ref() {
                write_source_cache(path, &fingerprint, &pack_rows);
            }
        }
    }

    let mut out = Vec::new();
    if let Some(hit) = cached_episode { out.extend(hit); } else { out.extend(episode_rows); }
    if let Some(hit) = cached_packs { out.extend(hit); } else { out.extend(pack_rows); }
    if out.is_empty() {
        return Err(if errors.is_empty() {
            "ningún addon devolvió torrents".into()
        } else {
            errors.join(" · ")
        });
    }
    Ok(out)
}

async fn tagged(
    bucket: CacheBucket,
    job: impl std::future::Future<Output = Result<Vec<SourceCandidate>, String>>,
) -> (CacheBucket, Result<Vec<SourceCandidate>, String>) {
    (bucket, job.await)
}

fn mediafusion_base(url: Option<&str>) -> Option<String> {
    let base = crate::settings::normalize_stremio_base(url.unwrap_or(""));
    if base.is_empty() { None } else { Some(base) }
}

fn addon_origin(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_uppercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
        if out.len() >= 24 {
            break;
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() { "ADDON".into() } else { out }
}

/// Newznab (`t=movie` o `t=tvsearch`). Un fallo devuelve lista vacía.
///
/// TorBox no publica un buscador Usenet por IMDb: el índice es el Newznab del
/// usuario y la caché/reproducción van por `usenet/checkcached` y
/// `createusenetdownload`. El hash es el MD5 del enlace NZB, que es lo que
/// TorBox usa en `checkcached`.
pub async fn probe_newznab(base_url: &str, api_key: &str) -> Result<serde_json::Value, String> {
    let base = base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("indica la URL del indexer en Ajustes → Servicios".into());
    }
    let endpoint = if base.to_ascii_lowercase().ends_with("/api") {
        base.to_string()
    } else {
        format!("{base}/api")
    };
    let url = reqwest::Url::parse_with_params(&endpoint, &[("t", "caps"), ("apikey", api_key.trim())])
        .map_err(|_| "la URL de Newznab no es válida".to_string())?;
    let client = reqwest::Client::builder()
        .user_agent(AGENT)
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|err| format!("no pude crear el cliente HTTP: {err}"))?;
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|err| format!("no pude conectar con Newznab: {err}"))?;
    if !response.status().is_success() {
        return Err(format!("Newznab respondió {}", response.status().as_u16()));
    }
    let body = response.text().await.unwrap_or_default();
    let lower = body.to_ascii_lowercase();
    if lower.contains("<error") && !lower.contains("<caps") {
        return Err("Newznab rechazó la API key o la URL".into());
    }
    if !lower.contains("<caps") && !lower.contains("newznab") {
        return Err("la respuesta no parece un indexer Newznab".into());
    }
    Ok(serde_json::json!({
        "ok": true,
        "detail": "Newznab responde correctamente",
    }))
}

async fn fetch_newznab(
    client: &reqwest::Client,
    base_url: &str,
    api_key: &str,
    imdb_id: &str,
    season: Option<u32>,
    episode: Option<u32>,
    audio: AudioPreference,
) -> Vec<SourceCandidate> {
    let Some(url) = newznab_endpoint(base_url, api_key, imdb_id, season, episode) else {
        return Vec::new();
    };
    let response = match client.get(url).timeout(Duration::from_secs(12)).send().await {
        Ok(response) => response,
        Err(_) => return Vec::new(),
    };
    if !response.status().is_success() {
        return Vec::new();
    }
    let body = response.text().await.unwrap_or_default();
    newznab_items(&body)
        .into_iter()
        .filter_map(|item| newznab_candidate(item, season, episode, audio))
        .take(40)
        .collect()
}

fn newznab_endpoint(base_url: &str, api_key: &str, imdb_id: &str, season: Option<u32>, episode: Option<u32>) -> Option<String> {
    let base = base_url.trim().trim_end_matches('/');
    let key = api_key.trim();
    let imdb = imdb_id.trim().trim_start_matches("tt");
    if base.is_empty() || key.is_empty() || imdb.is_empty() {
        return None;
    }
    let endpoint = if base.to_ascii_lowercase().ends_with("/api") {
        base.to_string()
    } else {
        format!("{base}/api")
    };
    let mut url = reqwest::Url::parse(&endpoint).ok()?;
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("apikey", key);
        query.append_pair("imdbid", imdb);
        query.append_pair("limit", "50");
        match (season, episode) {
            (Some(season), Some(episode)) => {
                query.append_pair("t", "tvsearch");
                query.append_pair("season", &season.to_string());
                query.append_pair("ep", &episode.to_string());
            }
            _ => {
                query.append_pair("t", "movie");
            }
        }
    }
    Some(url.into())
}

struct NewznabHit {
    title: String,
    nzb: String,
    size: u64,
}

fn newznab_items(xml: &str) -> Vec<NewznabHit> {
    let mut out = Vec::new();
    for item in xml.split("<item").skip(1) {
        let item = item.split("</item>").next().unwrap_or(item);
        if newznab_attr(item, "password").is_some_and(|value| value != "0" && !value.is_empty()) {
            continue;
        }
        let title = xml_text(item, "title");
        let nzb = xml_attr(item, "enclosure", "url").unwrap_or_else(|| xml_text(item, "link"));
        if title.trim().is_empty() || !nzb.starts_with("http") {
            continue;
        }
        let size = newznab_attr(item, "size")
            .and_then(|value| value.parse().ok())
            .or_else(|| xml_attr(item, "enclosure", "length").and_then(|value| value.parse().ok()))
            .unwrap_or(0);
        out.push(NewznabHit { title: title.trim().to_string(), nzb, size });
    }
    out
}

fn xml_text(item: &str, tag: &str) -> String {
    let open = format!("<{tag}");
    let Some(start) = item.find(&open) else { return String::new() };
    let rest = &item[start + open.len()..];
    let Some(end_tag) = rest.find('>') else { return String::new() };
    let body = &rest[end_tag + 1..];
    let close = format!("</{tag}>");
    let text = body.split(&close).next().unwrap_or("").trim();
    let text = text.strip_prefix("<![CDATA[").and_then(|value| value.strip_suffix("]]>")).unwrap_or(text);
    text.replace("&amp;", "&").replace("&quot;", "\"").replace("&apos;", "'").trim().to_string()
}

fn xml_attr(item: &str, tag: &str, attr: &str) -> Option<String> {
    let open = format!("<{tag}");
    let start = item.find(&open)?;
    let rest = &item[start..];
    let end = rest.find('>')?;
    let head = &rest[..end];
    let key = format!("{attr}=\"");
    let value = head.split(&key).nth(1)?.split('"').next()?;
    Some(value.replace("&amp;", "&"))
}

fn newznab_attr(item: &str, name: &str) -> Option<String> {
    let mut rest = item;
    while let Some(pos) = rest.find("name=\"") {
        let after = &rest[pos + 6..];
        let found = after.split('"').next().unwrap_or("");
        let tail = after.get(found.len()..).unwrap_or("");
        if found.eq_ignore_ascii_case(name) {
            let value_pos = tail.find("value=\"")?;
            let value = tail[value_pos + 7..].split('"').next().unwrap_or("");
            return Some(value.to_string());
        }
        rest = after;
    }
    None
}

fn newznab_candidate(hit: NewznabHit, season: Option<u32>, episode: Option<u32>, audio: AudioPreference) -> Option<SourceCandidate> {
    let flags = classify_audio(&hit.title, "NEWZNAB");
    let (episode_hit, is_pack) = classify_release(&hit.title, season, episode);
    let hash = md5_hex(hit.nzb.as_bytes());
    Some(SourceCandidate {
        info_hash: hash,
        title: hit.title.clone(),
        quality: quality_of(&hit.title).to_string(),
        audio: audio_label(flags).to_string(),
        seeders: 0,
        size: format_bytes(hit.size),
        size_bytes: hit.size,
        tracker: host_of(&hit.nzb),
        cached: false,
        episode_match: episode_hit,
        is_pack,
        audio_match: audio.matches(flags),
        origin: "TORBOX NEWS".into(),
        direct_url: String::new(),
        source_type: "usenet".into(),
        debrid: String::new(),
        nzb_url: hit.nzb,
    })
}

fn md5_hex(message: &[u8]) -> String {
    const SHIFT: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1, 0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
    ];
    let mut state = [0x67452301u32, 0xefcdab89, 0x98badcfe, 0x10325476];
    let mut msg = message.to_vec();
    let bits = (message.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_le_bytes());
    for chunk in msg.chunks(64) {
        let mut words = [0u32; 16];
        for (index, word) in words.iter_mut().enumerate() {
            let offset = index * 4;
            *word = u32::from_le_bytes([chunk[offset], chunk[offset + 1], chunk[offset + 2], chunk[offset + 3]]);
        }
        let (mut a, mut b, mut c, mut d) = (state[0], state[1], state[2], state[3]);
        for index in 0..64 {
            let (f, g) = if index < 16 {
                ((b & c) | (!b & d), index)
            } else if index < 32 {
                ((d & b) | (!d & c), (5 * index + 1) % 16)
            } else if index < 48 {
                (b ^ c ^ d, (3 * index + 5) % 16)
            } else {
                (c ^ (b | !d), (7 * index) % 16)
            };
            let next = a.wrapping_add(f).wrapping_add(K[index]).wrapping_add(words[g]).rotate_left(SHIFT[index]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(next);
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
    }
    let mut out = String::with_capacity(32);
    for word in state {
        for byte in word.to_le_bytes() {
            out.push_str(&format!("{byte:02x}"));
        }
    }
    out
}

fn host_of(url: &str) -> String {
    reqwest::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(|host| host.trim_start_matches("www.").to_string()))
        .unwrap_or_default()
}

/// Consulta `{base}/dmm/filtered` y convierte cada fila en un candidato.
///
/// Un fallo, un 404 o el timeout de 6 s devuelven lista vacía: el resto de
/// proveedores sigue su curso.
async fn fetch_zilean_sources(
    client: &reqwest::Client,
    base_url: &str,
    imdb_id: &str,
    season: Option<u32>,
    episode: Option<u32>,
    audio: AudioPreference,
) -> Vec<SourceCandidate> {
    let Some(url) = zilean_endpoint(base_url, imdb_id, season, episode) else {
        return Vec::new();
    };
    let response = match client.get(url).timeout(Duration::from_secs(6)).send().await {
        Ok(response) => response,
        Err(_) => return Vec::new(),
    };
    if !response.status().is_success() {
        return Vec::new();
    }
    let value = match response.json::<serde_json::Value>().await {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    zilean_rows(&value)
        .into_iter()
        .filter_map(|row| zilean_candidate(&row, season, episode, audio))
        .collect()
}

/// `{base}/dmm/filtered?imdbId=&season=` sin episodio: packs de esa temporada.
///
/// Se descarta un capítulo suelto (de este u otro número). Un fallo no afecta
/// al resto de proveedores.
async fn fetch_zilean_packs(
    client: &reqwest::Client,
    base_url: &str,
    imdb_id: &str,
    season: u32,
    episode: Option<u32>,
    audio: AudioPreference,
) -> Vec<SourceCandidate> {
    let Some(url) = zilean_pack_endpoint(base_url, imdb_id, season) else {
        return Vec::new();
    };
    let response = match client.get(url).timeout(Duration::from_secs(6)).send().await {
        Ok(response) => response,
        Err(_) => return Vec::new(),
    };
    if !response.status().is_success() {
        return Vec::new();
    }
    let value = match response.json::<serde_json::Value>().await {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    zilean_rows(&value)
        .into_iter()
        .filter_map(|row| zilean_candidate(&row, Some(season), episode, audio))
        .filter(|candidate| candidate.is_pack)
        .collect()
}

fn zilean_pack_endpoint(base_url: &str, imdb_id: &str, season: u32) -> Option<String> {
    let base = base_url.trim().trim_end_matches('/');
    if base.is_empty() || imdb_id.trim().is_empty() {
        return None;
    }
    let mut url = reqwest::Url::parse(&format!("{base}/dmm/filtered")).ok()?;
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("imdbId", imdb_id.trim());
        query.append_pair("season", &season.to_string());
    }
    Some(url.into())
}

fn zilean_endpoint(base_url: &str, imdb_id: &str, season: Option<u32>, episode: Option<u32>) -> Option<String> {
    let base = base_url.trim().trim_end_matches('/');
    if base.is_empty() || imdb_id.trim().is_empty() {
        return None;
    }
    let mut url = reqwest::Url::parse(&format!("{base}/dmm/filtered")).ok()?;
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("imdbId", imdb_id.trim());
        if let (Some(season), Some(episode)) = (season, episode) {
            query.append_pair("season", &season.to_string());
            query.append_pair("episode", &episode.to_string());
        }
    }
    Some(url.into())
}

fn zilean_rows(value: &serde_json::Value) -> Vec<serde_json::Value> {
    match value {
        serde_json::Value::Array(items) => items.clone(),
        serde_json::Value::Object(map) => ["data", "results", "value", "items"]
            .iter()
            .find_map(|key| map.get(*key).and_then(|item| item.as_array()).cloned())
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn zilean_candidate(
    row: &serde_json::Value,
    season: Option<u32>,
    episode: Option<u32>,
    audio: AudioPreference,
) -> Option<SourceCandidate> {
    let raw_hash = row["info_hash"]
        .as_str()
        .or_else(|| row["infoHash"].as_str())
        .or_else(|| row["hash"].as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if !is_info_hash(&raw_hash) {
        return None;
    }
    let title = row["raw_title"].as_str().or_else(|| row["title"].as_str()).unwrap_or("").trim().to_string();
    if title.is_empty() {
        return None;
    }
    let size_bytes = json_bytes(&row["size"]);
    let languages = language_list(&row["languages"]);
    let flags = zilean_flags(&title, &languages);
    let quality_field = row["quality"].as_str().unwrap_or("");
    let (episode_hit, is_pack) = classify_release(&title, season, episode);
    Some(SourceCandidate {
        info_hash: raw_hash,
        quality: zilean_quality(&title, quality_field).to_string(),
        audio: audio_label(flags).to_string(),
        seeders: 0,
        size: format_bytes(size_bytes),
        size_bytes,
        tracker: "Zilean".into(),
        cached: false,
        episode_match: episode_hit,
        is_pack,
        audio_match: audio.matches(flags),
        origin: "ZILEAN".into(),
        direct_url: String::new(),
        source_type: "torrent".into(),
        debrid: String::new(),
        nzb_url: String::new(),
        title,
    })
}

fn json_bytes(value: &serde_json::Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_i64().filter(|size| *size > 0).map(|size| size as u64))
        .or_else(|| value.as_f64().filter(|size| size.is_finite() && *size > 0.0).map(|size| size as u64))
        .or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()))
        .unwrap_or(0)
}

fn language_list(value: &serde_json::Value) -> Vec<String> {
    match value {
        serde_json::Value::Array(items) => items
            .iter()
            .filter_map(|item| item.as_str().or_else(|| item["name"].as_str()).map(str::to_string))
            .collect(),
        serde_json::Value::String(text) => text.split([',', '|']).map(|part| part.trim().to_string()).filter(|part| !part.is_empty()).collect(),
        _ => Vec::new(),
    }
}

/// `languages` con español suma doblaje solo si el título no es de subtítulos.
fn zilean_flags(title: &str, languages: &[String]) -> AudioFlags {
    let lower = title.to_lowercase();
    let tokens = audio_tokens(title);
    if subtitle_forces_vo(&lower, &tokens) {
        return AudioFlags::default();
    }
    let flags = classify_audio(title, "ZILEAN");
    if flags.castellano || flags.latino || flags.multi {
        return flags;
    }
    let spanish = languages.iter().any(|lang| {
        let lang = lang.trim().to_ascii_lowercase();
        if lang.contains("sub") {
            return false;
        }
        matches!(lang.as_str(), "es" | "spa" | "spanish" | "es-es" | "castellano") || lang.starts_with("es-")
    });
    if spanish {
        AudioFlags { castellano: true, ..AudioFlags::default() }
    } else {
        flags
    }
}

fn zilean_quality<'a>(title: &str, field: &'a str) -> &'a str {
    let from_title = quality_of(title);
    if from_title != "SD" {
        return from_title;
    }
    let from_field = quality_of(field);
    if from_field != "SD" { from_field } else { from_title }
}

async fn fetch_streams(
    client: reqwest::Client,
    url: String,
    name: String,
    origin: String,
    season: Option<u32>,
    episode: Option<u32>,
    audio: AudioPreference,
) -> Result<Vec<SourceCandidate>, String> {
    let response = client
        .get(&url)
        .send()
        .await
        .map_err(|err| format!("no pude conectar con {name}: {err}"))?;
    if !response.status().is_success() {
        return Err(format!("{name} respondió {}", response.status().as_u16()));
    }
    let value: serde_json::Value = response
        .json()
        .await
        .map_err(|err| format!("respuesta ilegible de {name}: {err}"))?;

    let mut out = Vec::new();
    for stream in value["streams"].as_array().cloned().unwrap_or_default() {
        if let Some(candidate) = candidate_of(&stream, season, episode, audio, &origin) {
            out.push(candidate);
        }
    }
    Ok(out)
}

fn is_info_hash(value: &str) -> bool {
    value.len() == 40 && value.chars().all(|ch| ch.is_ascii_hexdigit())
}

/// URL que un addon ya deja lista para reproducir (o una redirección a ella).
fn stream_direct_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return false;
    }
    const MARKERS: &[&str] = &[
        "/playback/",
        "/play/",
        "/resolve/",
        "/strem/",
        "/link/",
        "/download/",
        "/v0/store/",
    ];
    MARKERS.iter().any(|marker| lower.contains(marker))
        || [".mkv", ".mp4", ".m3u8", ".avi"].iter().any(|ext| lower.split(['?', '#']).next().unwrap_or("").ends_with(ext))
}

fn candidate_of(
    stream: &serde_json::Value,
    season: Option<u32>,
    episode: Option<u32>,
    audio: AudioPreference,
    origin: &str,
) -> Option<SourceCandidate> {
    let raw_hash = stream["infoHash"].as_str().unwrap_or("").trim().to_ascii_lowercase();
    let url = stream["url"].as_str().unwrap_or("").trim();
    let info_hash = if is_info_hash(&raw_hash) { raw_hash } else { String::new() };
    let direct_url = if stream_direct_url(url) { url.to_string() } else { String::new() };
    if info_hash.is_empty() && direct_url.is_empty() {
        return None;
    }
    let name = stream["name"].as_str().unwrap_or("");
    let detail = stream["title"].as_str().unwrap_or("");
    let description = stream["description"].as_str().unwrap_or("");
    let filename = stream["behaviorHints"]["filename"].as_str().unwrap_or("");
    let text = format!("{detail} {name} {description} {filename}");
    let (size, size_bytes) = parse_size(&text);
    let flags = classify_audio(&text, origin);
    let episode_source = if filename.is_empty() { &text } else { filename };
    let (episode_hit, is_pack) = classify_release(episode_source, season, episode);
    // Un enlace directo (`/play/…`) que el addon marca como «sin fuentes»
    // sigue siendo reproducible, pero no es caché instantánea: `DIRECT` solo
    // cuando el propio addon lo da por servido.
    let instant = !direct_url.is_empty() && !no_sources(&text);
    Some(SourceCandidate {
        info_hash,
        title: release_title(detail, name, description, filename),
        quality: quality_of(&text).to_string(),
        audio: audio_label(flags).to_string(),
        seeders: parse_seeders(&text),
        size,
        size_bytes,
        tracker: parse_tracker(&text),
        cached: false,
        episode_match: episode_hit,
        is_pack,
        audio_match: audio.matches(flags),
        origin: origin.to_string(),
        source_type: "torrent".into(),
        debrid: if instant { "DIRECT".into() } else { String::new() },
        nzb_url: String::new(),
        direct_url,
    })
}

/// Nombre visible del release.
///
/// Torrentio lo pone en la primera línea de `title`. Torz deja ahí solo
/// `[TB]` o `[AD]` y el archivo va en `description` (línea 📁) o en
/// `behaviorHints.filename`.
fn release_title(detail: &str, name: &str, description: &str, filename: &str) -> String {
    let detail_line = first_line(detail);
    if useful_title(&detail_line) {
        return detail_line;
    }
    let file_line = first_line(filename);
    if useful_title(&file_line) {
        return file_line;
    }
    if let Some(from_description) = release_from_description(description) {
        return from_description;
    }
    let name_line = first_line(name);
    if useful_title(&name_line) {
        return name_line;
    }
    if !detail_line.is_empty() {
        detail_line
    } else {
        name_line
    }
}

fn first_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
        .to_string()
}

/// `[TB]`, `[AD]` y similares no son el nombre del release.
fn useful_title(line: &str) -> bool {
    let compact: String = line.chars().filter(|ch| ch.is_ascii_alphanumeric()).collect();
    let tag = compact.to_ascii_lowercase();
    !line.trim().is_empty()
        && !matches!(
            tag.as_str(),
            "tb" | "ad" | "rd" | "pm" | "oc" | "dl" | "ed" | "pk" | "offcloud"
        )
}

fn release_from_description(description: &str) -> Option<String> {
    let mut fallback = None;
    for line in description.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if let Some(rest) = line.strip_prefix('📁') {
            let name = rest.trim();
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
        if fallback.is_none() && useful_title(line) && !is_stat_line(line) {
            fallback = Some(line.to_string());
        }
    }
    fallback
}

fn is_stat_line(line: &str) -> bool {
    line.starts_with(['💿', '📺', '📦', '🏷', '👤', '💾', '🎧', '⚙'])
}

/// El mismo `.mkv` llega por varios addons (o por varias cuentas) con un hash
/// distinto o sin hash, y con la etiqueta del sitio en el nombre. Se compara el
/// archivo, no el enlace: mismo nombre normalizado y mismo tamaño.
///
/// El tamaño entra en la comparación para no fundir dos releases distintos que
/// solo comparten título y resolución (p. ej. 1080p de dos trackers).
fn same_file(a: &SourceCandidate, b: &SourceCandidate) -> bool {
    if !a.info_hash.is_empty() && a.info_hash.eq_ignore_ascii_case(&b.info_hash) {
        return true;
    }
    if !a.direct_url.is_empty()
        && !b.direct_url.is_empty()
        && a.direct_url.eq_ignore_ascii_case(&b.direct_url)
    {
        return true;
    }
    let left = release_fingerprint(&a.title);
    if left.is_empty() || left != release_fingerprint(&b.title) {
        return false;
    }
    a.size_bytes == 0 || b.size_bytes == 0 || a.size_bytes == b.size_bytes
}

/// Nombre del release sin extensión, sin etiquetas de sitio y con un espacio
/// entre palabras. `[www.pctnew.com]` fuera; `[Castellano]` dentro.
fn release_fingerprint(title: &str) -> String {
    let lower = title.to_lowercase();
    let without_ext = match lower.rfind('.') {
        Some(index) if EXTENSIONS.iter().any(|ext| lower[index..].starts_with(ext)) => &lower[..index],
        _ => lower.as_str(),
    };
    spaced_lower(&strip_site_tags(without_ext))
}

const EXTENSIONS: [&str; 6] = [".mkv", ".mp4", ".avi", ".m4v", ".mov", ".wmv"];

/// Marcas de que el contenido entre corchetes es un sitio y no un dato del
/// release (`1080p`, `Castellano`, `3D-SBS`).
const SITE_TAG_HINTS: [&str; 14] = [
    "www.",
    "http",
    ".com",
    ".org",
    ".net",
    ".biz",
    ".tv",
    ".cc",
    ".es",
    ".info",
    "popcorntime",
    "newpct",
    "elitetorrent",
    "torrent",
];

fn strip_site_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut tag = String::new();
    let mut in_tag = false;
    let flush = |out: &mut String, tag: &str| {
        let lower = tag.to_lowercase();
        if !SITE_TAG_HINTS.iter().any(|hint| lower.contains(hint)) {
            out.push(' ');
            out.push_str(tag);
            out.push(' ');
        }
    };
    for ch in text.chars() {
        match ch {
            '[' | '(' | '{' => {
                in_tag = true;
                tag.clear();
            }
            ']' | ')' | '}' if in_tag => {
                in_tag = false;
                flush(&mut out, &tag);
            }
            _ if in_tag => tag.push(ch),
            _ => out.push(ch),
        }
    }
    if in_tag {
        flush(&mut out, &tag);
    }
    out
}

/// El addon avisa de que el torrent no tiene fuentes (`⏳`, «0 fuentes»).
/// El enlace existe y se puede intentar, pero no se anuncia como caché.
fn no_sources(text: &str) -> bool {
    if text.contains('⏳') {
        return true;
    }
    let lower = text.to_lowercase();
    lower.contains("0 fuentes") || lower.contains("0 seeds") || lower.contains("no sources")
}

/// El mismo archivo aparece en varios addons: se queda el listado más completo
/// (idioma, metadatos, seeders) y se conserva el origen de mayor prioridad.
fn dedupe(candidates: &mut Vec<SourceCandidate>) {
    let mut kept: Vec<SourceCandidate> = Vec::new();
    for candidate in candidates.drain(..) {
        match kept.iter_mut().find(|item| same_file(item, &candidate)) {
            Some(existing) if better_listing(&candidate, existing) => {
                let previous = existing.clone();
                *existing = candidate;
                absorb(existing, &previous);
            }
            Some(existing) => absorb(existing, &candidate),
            None => kept.push(candidate),
        }
    }
    *candidates = kept;
}

fn completeness(candidate: &SourceCandidate) -> u32 {
    u32::from(!candidate.title.is_empty())
        + u32::from(!candidate.tracker.is_empty())
        + u32::from(candidate.seeders > 0)
        + u32::from(candidate.size_bytes > 0)
        + u32::from(!candidate.direct_url.is_empty())
        // Un enlace que el debrid ya sirve gana al que solo está anunciado.
        + u32::from(!candidate.debrid.is_empty())
        + u32::from(candidate.audio != "VO")
}

fn origin_rank(origin: &str) -> u8 {
    match origin {
        "TORRENTIO-ES" => 4,
        "PEERFLIX" => 3,
        "MEDIAFUSION" => 2,
        "TORRENTIO" => 1,
        _ => 0,
    }
}

fn absorb(existing: &mut SourceCandidate, extra: &SourceCandidate) {
    if existing.direct_url.is_empty() && !extra.direct_url.is_empty() {
        existing.direct_url = extra.direct_url.clone();
    }
    if existing.tracker.is_empty() && !extra.tracker.is_empty() {
        existing.tracker = extra.tracker.clone();
    }
    if extra.title.len() > existing.title.len() {
        existing.title = extra.title.clone();
    }
    if extra.seeders > existing.seeders {
        existing.seeders = extra.seeders;
    }
    if extra.is_pack {
        existing.is_pack = true;
        existing.episode_match = false;
    }
    if existing.size_bytes == 0 && extra.size_bytes > 0 {
        existing.size = extra.size.clone();
        existing.size_bytes = extra.size_bytes;
    }
    if origin_rank(&extra.origin) > origin_rank(&existing.origin) {
        existing.origin = extra.origin.clone();
    }
}

fn better_listing(candidate: &SourceCandidate, existing: &SourceCandidate) -> bool {
    match language_rank(&candidate.audio).cmp(&language_rank(&existing.audio)) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => match completeness(candidate).cmp(&completeness(existing)) {
            std::cmp::Ordering::Greater => true,
            std::cmp::Ordering::Less => false,
            std::cmp::Ordering::Equal => {
                candidate.seeders > existing.seeders
                    || (candidate.seeders == existing.seeders
                        && origin_rank(&candidate.origin) > origin_rank(&existing.origin))
            }
        },
    }
}

/// `ES` por encima de `MULTI`, `LAT` y `VO`.
fn language_rank(audio: &str) -> u8 {
    match audio {
        "ES" => 3,
        "MULTI" => 2,
        "LAT" => 1,
        _ => 0,
    }
}

/// Puntos de prioridad: idioma, preferencia del usuario, caché Debrid y calidad.
/// Los seeders solo desempatan.
fn score(candidate: &SourceCandidate) -> i32 {
    let cloud = if candidate.origin.contains("Cloud") { 10_000 } else { 0 };
    let language = match candidate.audio.as_str() {
        "ES" => 100,
        "MULTI" => 75,
        "LAT" => 40,
        _ => 0,
    };
    let preference = if candidate.audio_match { 20 } else { 0 };
    let cache = if candidate.cached { 30 } else { 0 };
    let quality = match candidate.quality.as_str() {
        "2160p" => 15,
        "1080p" => 10,
        "720p" => 5,
        _ => 0,
    };
    // Un pack de la misma calidad queda justo por debajo del capítulo suelto.
    let pack = if candidate.is_pack { 2 } else { 0 };
    // Enlace directo que el addon no da por servido («0 fuentes»): se lista,
    // pero por detrás de los que sí están en caché.
    let pending = if !candidate.direct_url.is_empty() && candidate.debrid.is_empty() { 25 } else { 0 };
    language + preference + cache + quality + cloud - pack - pending
}

/// Orden final: score (idioma + caché + calidad) y, a igualdad, más seeders.
fn rank(candidate: &SourceCandidate) -> (i32, u32, u8, u64) {
    (
        score(candidate),
        candidate.seeders,
        u8::from(candidate.episode_match),
        candidate.size_bytes,
    )
}

/// Resoluciones que reconoce `quality_of`, en el orden del cupo del panel.
const QUALITY_BUCKETS: [&str; 4] = ["2160p", "1080p", "720p", "SD"];

fn reserved_audio(audio: &str) -> bool {
    audio == "ES" || audio == "MULTI"
}

/// ES y MULTI pasan enteros a `checkcached`. LAT y VO rellenan hasta 200.
///
/// El bonus de caché todavía no se conoce: recortar por seeders un castellano
/// poco compartido lo dejaría fuera aunque TorBox lo tuviera listo.
fn cap_before_cache(candidates: Vec<SourceCandidate>) -> Vec<SourceCandidate> {
    if candidates.len() <= MAX_CANDIDATES {
        return candidates;
    }
    let mut spanish = Vec::new();
    let mut rest = Vec::new();
    for candidate in candidates {
        if reserved_audio(&candidate.audio) {
            spanish.push(candidate);
        } else {
            rest.push(candidate);
        }
    }
    if spanish.len() >= MAX_CANDIDATES {
        return spanish;
    }
    rest.sort_by(|a, b| rank(b).cmp(&rank(a)));
    rest.truncate(MAX_CANDIDATES - spanish.len());
    spanish.append(&mut rest);
    spanish
}

/// Cupo por resolución después de ordenar por score.
///
/// Hasta 6 `ES`/`MULTI` y hasta 2 `LAT`/`VO` en cada resolución. El castellano
/// entra primero porque ya va delante en `rank`, así que un 4K en inglés no
/// puede ocupar su hueco.
///
/// Las filas del origen preferido (PeLis) se colocan arriba y se les guardan
/// `PREFERRED_PER_QUALITY` huecos en cada resolución: si no, el cupo se llena
/// con los addons de más seeders y ese origen nunca aparece.
fn diversify(candidates: Vec<SourceCandidate>, limit: usize) -> Vec<SourceCandidate> {
    let mut preferred = [0usize; 4];
    let mut other = [0usize; 4];
    let mut output = Vec::new();
    let mut placed = vec![false; candidates.len()];

    for (index, candidate) in candidates.iter().enumerate() {
        if output.len() >= limit {
            break;
        }
        if !candidate.origin.eq_ignore_ascii_case(PREFERRED_ORIGIN) {
            continue;
        }
        let slot = quality_slot(&candidate.quality);
        if reserved_audio(&candidate.audio) {
            if preferred[slot] >= PREFERRED_PER_QUALITY {
                continue;
            }
            preferred[slot] += 1;
        } else {
            if other[slot] >= OTHER_PER_QUALITY {
                continue;
            }
            other[slot] += 1;
        }
        placed[index] = true;
        output.push(candidate.clone());
    }

    for (index, candidate) in candidates.into_iter().enumerate() {
        if output.len() >= limit {
            break;
        }
        if placed[index] {
            continue;
        }
        let slot = quality_slot(&candidate.quality);
        if reserved_audio(&candidate.audio) {
            if preferred[slot] >= ES_MULTI_PER_QUALITY {
                continue;
            }
            preferred[slot] += 1;
        } else if other[slot] >= OTHER_PER_QUALITY {
            continue;
        } else {
            other[slot] += 1;
        }
        output.push(candidate);
    }
    output
}

/// Cubo de `QUALITY_BUCKETS` de una resolución (`SD` si no reconoce el valor).
fn quality_slot(quality: &str) -> usize {
    QUALITY_BUCKETS
        .iter()
        .position(|bucket| *bucket == quality)
        .unwrap_or(QUALITY_BUCKETS.len() - 1)
}

// ---------------------------------------------------------------------------
// Análisis del nombre del release (sin dependencias externas)
// ---------------------------------------------------------------------------

/// Texto que sigue al marcador (`👤`, `💾`, `⚙`).
fn after_marker<'a>(text: &'a str, marker: char) -> Option<&'a str> {
    let index = text.find(marker)?;
    Some(&text[index + marker.len_utf8()..])
}

fn parse_seeders(text: &str) -> u32 {
    let Some(rest) = after_marker(text, '👤') else {
        return 0;
    };
    rest.trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .unwrap_or(0)
}

fn parse_size(text: &str) -> (String, u64) {
    let Some(rest) = after_marker(text, '💾').or_else(|| after_marker(text, '📦')) else {
        return ("—".to_string(), 0);
    };
    let mut parts = rest.trim_start().split_whitespace();
    let (Some(value), Some(unit)) = (parts.next(), parts.next()) else {
        return ("—".to_string(), 0);
    };
    let Ok(number) = value.replace(',', ".").parse::<f64>() else {
        return ("—".to_string(), 0);
    };
    let unit = unit.to_ascii_uppercase();
    let factor = match unit.as_str() {
        "TB" => 1024u64.pow(4),
        "GB" => 1024u64.pow(3),
        "MB" => 1024u64.pow(2),
        _ => return ("—".to_string(), 0),
    };
    (format!("{} {unit}", trim_float(number)), (number * factor as f64) as u64)
}

/// `20.81` → `"20.81"`, `2.0` → `"2"`.
fn trim_float(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn parse_tracker(text: &str) -> String {
    let Some(rest) = after_marker(text, '⚙') else {
        return String::new();
    };
    rest.trim_start_matches('\u{fe0f}')
        .split(['|', '\n'])
        .next()
        .unwrap_or("")
        .trim()
        .to_string()
}

fn quality_of(text: &str) -> &'static str {
    let text = text.to_lowercase();
    if text.contains("2160p") || text.contains("uhd") || contains_word(&text, "4k") {
        "2160p"
    } else if text.contains("1080p") {
        "1080p"
    } else if text.contains("720p") {
        "720p"
    } else {
        "SD"
    }
}

/// `contiene` exigiendo límites de palabra (letras y dígitos cuentan).
fn contains_word(text: &str, word: &str) -> bool {
    let haystack = text.to_lowercase();
    let needle = word.to_lowercase();
    if needle.is_empty() {
        return false;
    }
    let mut start = 0;
    while let Some(index) = haystack[start..].find(&needle) {
        let at = start + index;
        let before = haystack[..at].chars().next_back();
        let after = haystack[at + needle.len()..].chars().next();
        let is_word = |ch: Option<char>| ch.is_some_and(|value| value.is_alphanumeric());
        if !is_word(before) && !is_word(after) {
            return true;
        }
        start = at + needle.len();
    }
    false
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct AudioFlags {
    castellano: bool,
    latino: bool,
    multi: bool,
}

impl AudioPreference {
    fn matches(self, flags: AudioFlags) -> bool {
        match self {
            AudioPreference::Any => true,
            // MULTI genérico (sin castellano explícito) no entra en «solo castellano».
            AudioPreference::Castellano => flags.castellano,
            AudioPreference::Latino => flags.latino,
            AudioPreference::Vo => !flags.castellano && !flags.latino && !flags.multi,
        }
    }
}

/// Clasifica el audio mirando nombre, título, descripción y filename.
///
/// Los códigos cortos (`esp`, `spa`, `es`, `lat`, `pt`, `multi`, `dual`) solo
/// valen como token entero. `space`, `desperate`, `related` o `files` no cuentan.
/// El origen del addon (Peerflix, Torrentio) no implica castellano.
fn audio_flags(text: &str) -> AudioFlags {
    classify_audio(text, "")
}

/// Separa por cualquier carácter que no sea letra, dígito o vocal acentuada.
fn audio_tokens(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|ch: char| !matches!(ch, 'a'..='z' | '0'..='9' | 'á' | 'é' | 'í' | 'ó' | 'ú' | 'ñ'))
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .collect()
}

fn has_token(tokens: &[String], word: &str) -> bool {
    tokens.iter().any(|token| token == word)
}

const SPANISH_TRACKERS: [&str; 10] = [
    "mejortorrent",
    "wolfmax",
    "wolfmax4k",
    "dontorrent",
    "elitetorrent",
    "pctnew",
    "descargas2020",
    "torrentmas",
    "divxtotal",
    "subtorrents",
];

/// Minúsculas y sin tildes, para comparar títulos (`Élite` = `Elite`).
///
/// Solo se usa al emparejar la nube y los packs. La clasificación de audio
/// sigue mirando el texto con sus diacríticos.
fn unaccent(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.to_lowercase().chars() {
        out.push(match ch {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            'ñ' => 'n',
            other => other,
        });
    }
    out
}

/// Título plegado: sin tildes y con un espacio entre palabras.
fn fold_title(text: &str) -> String {
    spaced_lower(&unaccent(text))
}

/// Minúsculas y un espacio entre palabras. Los puntos y guiones no pegan tokens.
fn spaced_lower(text: &str) -> String {
    let mut out = String::new();
    let mut space = true;
    for ch in text.to_lowercase().chars() {
        if matches!(ch, 'a'..='z' | '0'..='9' | 'á' | 'é' | 'í' | 'ó' | 'ú' | 'ñ') {
            out.push(ch);
            space = false;
        } else if !space {
            out.push(' ');
            space = true;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Quita menciones a español que solo describen subtítulos.
fn strip_subtitle_phrases(text: &str) -> String {
    let mut padded = format!(" {} ", spaced_lower(text));
    const PHRASES: &[&str] = &[
        " multi subs ",
        " multisubs ",
        " spanish subtitles ",
        " subtitles spanish ",
        " spanish subs ",
        " subs spanish ",
        " spanish sub ",
        " sub spanish ",
        " es subs ",
        " subs es ",
        " spa subs ",
        " subs spa ",
        " esp subs ",
        " subs esp ",
        " sub esp ",
        " subesp ",
        " subtitulado ",
        " subtitulada ",
        " subtitulos ",
        " subtítulos ",
        " subtitles ",
        " subs ",
        " sub ",
    ];
    for phrase in PHRASES {
        while padded.contains(phrase) {
            padded = padded.replace(phrase, " ");
        }
    }
    padded
}

fn has_subtitle_marker(lower: &str) -> bool {
    let spaced = format!(" {} ", spaced_lower(lower));
    spaced.contains(" subs ")
        || spaced.contains(" sub ")
        || spaced.contains(" subtitles ")
        || spaced.contains(" subtitulado ")
        || spaced.contains(" subtitulada ")
        || spaced.contains(" subtitulos ")
        || spaced.contains(" subtítulos ")
        || spaced.contains(" multisubs ")
        || spaced.contains(" subesp ")
        || lower.contains("multi-subs")
        || lower.contains("multisubs")
        || lower.contains("subesp")
        || lower.contains("sub.esp")
}

fn has_spain_code(lower: &str) -> bool {
    lower.contains("es-es") || lower.contains("es_es") || lower.contains("es.es")
}

fn has_lat_signal(text: &str, lower: &str, tokens: &[String]) -> bool {
    text.contains("🇲🇽")
        || lower.contains("latino")
        || lower.contains("latinoamericano")
        || lower.contains("esp-lat")
        || lower.contains("esp_lat")
        || lower.contains("latam")
        || has_token(tokens, "lat")
        || has_token(tokens, "latam")
}

fn blocks_castellano(lower: &str, tokens: &[String]) -> bool {
    lower.contains("trono di spade")
        || lower.contains("pt-br")
        || lower.contains("pt_br")
        || has_token(tokens, "ita")
        || has_token(tokens, "italiano")
        || has_token(tokens, "stagi")
        || has_token(tokens, "portugues")
        || has_token(tokens, "português")
        || has_token(tokens, "dublado")
        || has_token(tokens, "comandotorrents")
}

fn spanish_audio_tokens(tokens: &[String]) -> bool {
    has_token(tokens, "esp")
        || has_token(tokens, "spa")
        || has_token(tokens, "es")
        || has_token(tokens, "spanish")
        || has_token(tokens, "español")
        || has_token(tokens, "espanol")
}

/// Doblaje en castellano: `castellano`, `español`, `esp`, `spa` o `es` como
/// palabra entera. Un `multi` sin esas palabras no entra aquí.
fn explicit_castellano(text: &str, lower: &str, tokens: &[String]) -> bool {
    if lower.contains("castellano")
        || has_spain_code(lower)
        || SPANISH_TRACKERS.iter().any(|name| lower.contains(name))
    {
        return true;
    }
    if text.contains("🇪🇸") && !has_subtitle_marker(lower) {
        return true;
    }
    let stripped = audio_tokens(&strip_subtitle_phrases(lower));
    spanish_audio_tokens(&stripped) || has_token(tokens, "es") || has_token(&stripped, "es")
}

fn has_audio_multi(lower: &str) -> bool {
    if lower.contains("multi-audio") || lower.contains("multiaudio") {
        return true;
    }
    let tokens = audio_tokens(&strip_subtitle_phrases(lower));
    has_token(&tokens, "multi") || has_token(&tokens, "dual")
}

/// Un release marcado como subtítulos (`subtitulado`, `vose`, `sub.esp`, `subs`…)
/// es VO. Solo se libra si dice `dual`/`multi`, o `castellano` junto con inglés.
fn subtitle_forces_vo(lower: &str, tokens: &[String]) -> bool {
    let marked = has_token(tokens, "vose")
        || has_token(tokens, "vos")
        || has_subtitle_marker(lower)
        || lower.contains("sub.esp")
        || lower.contains("sub esp");
    if !marked {
        return false;
    }
    if has_audio_multi(lower) {
        return false;
    }
    let castellano = lower.contains("castellano");
    let english = has_token(tokens, "ingles")
        || has_token(tokens, "inglés")
        || has_token(tokens, "english")
        || has_token(tokens, "eng")
        || lower.contains("inglés");
    !(castellano && english)
}

/// `🔊 Español - Inglés`: el addon declara las pistas de audio del archivo y
/// manda sobre lo que diga el nombre del release (`Subs`, `Sub`…).
fn has_audio_line(text: &str) -> bool {
    text.contains('🔊')
}

/// LAT gana a ES. Italiano y portugués nunca son ES. `multi` sin
/// `castellano`/`español`/`esp`/`spa`/`es` como palabra entera es MULTI,
/// para que «Solo castellano» lo oculte. `es` dentro de `series` o `files` no cuenta.
fn classify_audio(text: &str, _origin: &str) -> AudioFlags {
    let lower = text.to_lowercase();
    let tokens = audio_tokens(text);
    // Con una línea `🔊` explícita, «Subs» describe subtítulos y no audio.
    if !has_audio_line(text) && subtitle_forces_vo(&lower, &tokens) {
        return AudioFlags::default();
    }
    if has_lat_signal(text, &lower, &tokens) {
        return AudioFlags { latino: true, ..AudioFlags::default() };
    }
    if blocks_castellano(&lower, &tokens) {
        return if has_audio_multi(&lower) {
            AudioFlags { multi: true, ..AudioFlags::default() }
        } else {
            AudioFlags::default()
        };
    }
    if explicit_castellano(text, &lower, &tokens) {
        return AudioFlags { castellano: true, ..AudioFlags::default() };
    }
    if has_audio_multi(&lower) {
        return AudioFlags { multi: true, ..AudioFlags::default() };
    }
    AudioFlags::default()
}

fn audio_label(flags: AudioFlags) -> &'static str {
    if flags.castellano {
        "ES"
    } else if flags.multi {
        "MULTI"
    } else if flags.latino {
        "LAT"
    } else {
        "VO"
    }
}

/// `episode_match` solo si es el capítulo suelto. Un pack no cuenta como exacto.
fn classify_release(title: &str, season: Option<u32>, episode: Option<u32>) -> (bool, bool) {
    match (season, episode) {
        (Some(season), Some(episode)) => {
            let pack = season_pack(title, season);
            (!pack && episode_match(title, season, episode), pack)
        }
        _ => (true, false),
    }
}

/// Pack de `season`: `S01`, `Season 1`, `Temporada 1`, `Complete`/`Completa` o un rango (`1-10`, `E01-E10`).
/// Un único `S01E04` (u otro capítulo suelto) no lo es.
fn season_pack(title: &str, season: u32) -> bool {
    let upper = title.to_ascii_uppercase();
    let (bare, episodes) = season_markers(&upper, season);
    let mentioned = bare
        || !episodes.is_empty()
        || season_label(&upper, "SEASON", season)
        || season_label(&upper, "TEMPORADA", season);
    if !mentioned {
        return false;
    }
    if episode_range(&upper) || complete_word(&upper) {
        return true;
    }
    let mut episodes = episodes;
    episodes.extend(labeled_episodes(&upper));
    let distinct = distinct_numbers(&episodes);
    if distinct > 1 {
        return true;
    }
    if distinct == 1 {
        return false;
    }
    bare || season_label(&upper, "SEASON", season) || season_label(&upper, "TEMPORADA", season)
}

fn labeled_episodes(upper: &str) -> Vec<u32> {
    let mut found = Vec::new();
    for word in ["EPISODIO", "EPISODE", "CAPITULO", "CAPÍTULO"] {
        let mut from = 0;
        while let Some(pos) = upper[from..].find(word) {
            let abs = from + pos;
            let end = abs + word.len();
            let before = abs == 0 || !upper.as_bytes()[abs - 1].is_ascii_alphanumeric();
            if before {
                let rest = upper[end..].trim_start_matches(|ch: char| matches!(ch, '.' | '_' | ' ' | '-'));
                if let Some(number) = leading_number(rest) {
                    if number < 100 {
                        found.push(number);
                    }
                }
            }
            from = end;
        }
    }
    found
}

fn distinct_numbers(values: &[u32]) -> usize {
    let mut seen = values.to_vec();
    seen.sort_unstable();
    seen.dedup();
    seen.len()
}

fn season_markers(upper: &str, season: u32) -> (bool, Vec<u32>) {
    let chars: Vec<char> = upper.chars().collect();
    let mut bare = false;
    let mut episodes = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == 'S' {
            let (number, next) = read_number(&chars, index + 1);
            if number == Some(season) {
                let after = skip_separators(&chars, next);
                if after < chars.len() && chars[after] == 'E' {
                    if let (Some(episode), end) = read_number(&chars, after + 1) {
                        episodes.push(episode);
                        index = end;
                        continue;
                    }
                } else {
                    bare = true;
                }
            }
        } else if chars[index].is_ascii_digit() && (index == 0 || !chars[index - 1].is_ascii_alphanumeric()) {
            let (number, next) = read_number(&chars, index);
            if number == Some(season) {
                let after = skip_separators(&chars, next);
                if after < chars.len() && chars[after] == 'X' {
                    if let (Some(episode), end) = read_number(&chars, after + 1) {
                        episodes.push(episode);
                        index = end;
                        continue;
                    }
                }
            }
            index = next;
            continue;
        }
        index += 1;
    }
    (bare, episodes)
}

fn skip_separators(chars: &[char], mut index: usize) -> usize {
    while index < chars.len() && matches!(chars[index], '.' | '_' | ' ' | '-') {
        index += 1;
    }
    index
}

fn season_label(upper: &str, word: &str, season: u32) -> bool {
    let mut from = 0;
    while let Some(pos) = upper[from..].find(word) {
        let abs = from + pos;
        let end = abs + word.len();
        let before = abs == 0 || !upper.as_bytes()[abs - 1].is_ascii_alphanumeric();
        if before && end <= upper.len() {
            let rest = upper[end..].trim_start_matches(|ch: char| matches!(ch, '.' | '_' | ' ' | '-'));
            if leading_number(rest) == Some(season) {
                return true;
            }
        }
        from = end;
    }
    false
}

fn leading_number(text: &str) -> Option<u32> {
    let mut value: u32 = 0;
    let mut digits = 0;
    for ch in text.chars() {
        if !ch.is_ascii_digit() {
            break;
        }
        value = value.saturating_mul(10).saturating_add(ch as u32 - '0' as u32);
        digits += 1;
    }
    if digits > 0 { Some(value) } else { None }
}

fn complete_word(upper: &str) -> bool {
    ["COMPLETE", "COMPLETA", "COMPLETO"].iter().any(|word| word_boundary(upper, word))
}

fn word_boundary(text: &str, word: &str) -> bool {
    let mut from = 0;
    while let Some(pos) = text[from..].find(word) {
        let abs = from + pos;
        let end = abs + word.len();
        let before = abs == 0 || !text.as_bytes()[abs - 1].is_ascii_alphanumeric();
        let after = end >= text.len() || !text.as_bytes()[end].is_ascii_alphanumeric();
        if before && after {
            return true;
        }
        from = end;
    }
    false
}

fn episode_range(upper: &str) -> bool {
    let chars: Vec<char> = upper.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == 'E' || chars[index] == 'X' {
            if let (Some(start), next) = read_number(&chars, index + 1) {
                if let Some(end) = range_end(&chars, next) {
                    if start >= 1 && end > start && end <= 99 {
                        return true;
                    }
                }
                index = next;
                continue;
            }
        }
        if chars[index].is_ascii_digit() {
            let (Some(start), next) = read_number(&chars, index) else {
                index += 1;
                continue;
            };
            if index > 0 && chars[index - 1] == '.' {
                index = next;
                continue;
            }
            if let Some(end) = range_end(&chars, next) {
                if start >= 1 && end > start && start <= 99 && end <= 99 {
                    return true;
                }
            }
            index = next;
            continue;
        }
        index += 1;
    }
    false
}

fn range_end(chars: &[char], next: usize) -> Option<u32> {
    if next >= chars.len() || !matches!(chars[next], '-' | '~') {
        return None;
    }
    let mut index = skip_separators(chars, next + 1);
    if index < chars.len() && (chars[index] == 'E' || chars[index] == 'X') {
        index += 1;
    }
    read_number(chars, index).0
}

const CACHE_HIT_TTL: u64 = 30 * 60;
const CACHE_EMPTY_TTL: u64 = 10 * 60;

#[derive(Serialize, Deserialize)]
struct SourceCacheFile {
    saved_at: u64,
    empty: bool,
    /// Huella de la lista de addons que produjo el archivo. Si cambia (el
    /// usuario añade o quita un addon) la entrada deja de valer: si no, el
    /// addon nuevo no se consultaría hasta que caducase la caché.
    #[serde(default)]
    addons: String,
    candidates: Vec<SourceCandidate>,
}

/// Identifica la lista de addons que se va a consultar.
fn addons_fingerprint(addons: &[StreamAddon], active_debrid: Option<&str>) -> String {
    let mut urls: Vec<String> = addons
        .iter()
        .map(|addon| crate::settings::normalize_stremio_base(&addon.url).to_ascii_lowercase())
        .filter(|url| !url.is_empty())
        .collect();
    urls.sort();
    urls.dedup();
    format!("{}#{}", urls.join("|"), active_debrid.unwrap_or_default().trim())
}

fn cache_path(dir: &std::path::Path, imdb_id: &str, season: Option<u32>, episode: Option<u32>, pack: bool) -> std::path::PathBuf {
    let imdb: String = imdb_id.chars().filter(|ch| ch.is_ascii_alphanumeric()).take(20).collect();
    let name = if pack {
        format!("{imdb}_s{:02}pack.json", season.unwrap_or(0))
    } else {
        match (season, episode) {
            (Some(season), Some(episode)) => format!("{imdb}_s{season:02}e{episode:02}.json"),
            _ => format!("{imdb}_movie.json"),
        }
    };
    dir.join(name)
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

fn read_source_cache(path: &std::path::Path, fingerprint: &str) -> Option<Vec<SourceCandidate>> {
    let text = std::fs::read_to_string(path).ok()?;
    let file = serde_json::from_str::<SourceCacheFile>(&text).ok()?;
    // La lista de addons cambió (o el archivo es de antes de esta huella): la
    // entrada ya no representa lo que devolvería la búsqueda de ahora.
    if file.addons != fingerprint {
        let _ = std::fs::remove_file(path);
        return None;
    }
    let ttl = if file.empty { CACHE_EMPTY_TTL } else { CACHE_HIT_TTL };
    if unix_now().saturating_sub(file.saved_at) >= ttl {
        let _ = std::fs::remove_file(path);
        return None;
    }
    // Una entrada vacía (por un fallo temporal de los addons) no debe bloquear
    // la búsqueda: se descarta y se deja que se vuelva a consultar.
    if file.candidates.is_empty() {
        let _ = std::fs::remove_file(path);
        return None;
    }
    Some(file.candidates.into_iter().map(|mut item| {
        item.cached = false;
        item
    }).collect())
}

fn write_source_cache(path: &std::path::Path, fingerprint: &str, candidates: &[SourceCandidate]) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let candidates = candidates
        .iter()
        .cloned()
        .map(|mut item| {
            item.cached = false;
            item
        })
        .collect::<Vec<_>>();
    let file = SourceCacheFile {
        saved_at: unix_now(),
        empty: candidates.is_empty(),
        addons: fingerprint.to_string(),
        candidates,
    };
    if let Ok(body) = serde_json::to_vec(&file) {
        let _ = std::fs::write(path, body);
    }
}

fn purge_source_cache(dir: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let now = unix_now();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(file) = serde_json::from_str::<SourceCacheFile>(&text) else {
            let _ = std::fs::remove_file(&path);
            continue;
        };
        let ttl = if file.empty { CACHE_EMPTY_TTL } else { CACHE_HIT_TTL };
        if now.saturating_sub(file.saved_at) >= ttl {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// ¿El nombre del release es exactamente `SxxExx` (o `xxXxx`)?
fn episode_match(title: &str, season: u32, episode: u32) -> bool {
    let chars: Vec<char> = title.to_ascii_uppercase().chars().collect();
    let mut index = 0;
    while index < chars.len() {
        let current = chars[index];
        if current == 'S' {
            let (found_season, next) = read_number(&chars, index + 1);
            if let Some(found) = found_season {
                if next < chars.len() && chars[next] == 'E' {
                    let (found_episode, _) = read_number(&chars, next + 1);
                    if found_episode == Some(episode) && found == season {
                        return true;
                    }
                }
            }
        } else if current.is_ascii_digit() {
            let (found_season, next) = read_number(&chars, index);
            if let Some(found) = found_season {
                if next < chars.len() && chars[next] == 'X' {
                    let (found_episode, _) = read_number(&chars, next + 1);
                    if found_episode == Some(episode) && found == season {
                        return true;
                    }
                }
            }
        }
        index += 1;
    }
    false
}

fn read_number(chars: &[char], start: usize) -> (Option<u32>, usize) {
    let mut index = start;
    let mut value: u32 = 0;
    let mut digits = 0;
    while index < chars.len() && chars[index].is_ascii_digit() {
        value = value.saturating_mul(10).saturating_add(chars[index] as u32 - '0' as u32);
        index += 1;
        digits += 1;
    }
    (if digits > 0 { Some(value) } else { None }, index)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EJEMPLO: &str = "The Avengers (2012) 4320p HDR Ai Upscale 7.1 Atmos MultiDub/Sub Rifftrax -Mesc\n👤 3 💾 40.32 GB ⚙️ ThePirateBay\nMulti Subs / 🇬🇧 / 🇪🇸";

    #[test]
    fn lee_seeders_tamano_y_tracker_de_la_linea_de_torrentio() {
        assert_eq!(parse_seeders(EJEMPLO), 3);
        assert_eq!(parse_size(EJEMPLO).0, "40.32 GB");
        assert_eq!(parse_size(EJEMPLO).1, 43_293_270_343);
        assert_eq!(parse_tracker(EJEMPLO), "ThePirateBay");
        // Sin marcadores no inventa datos.
        assert_eq!(parse_seeders("sin datos"), 0);
        assert_eq!(parse_size("sin datos"), ("—".to_string(), 0));
        assert!(parse_tracker("sin datos").is_empty());
    }

    #[test]
    fn normaliza_el_tamano_sin_ceros_de_mas() {
        assert_eq!(parse_size("💾 6.50 GB").0, "6.5 GB");
        assert_eq!(parse_size("💾 2.00 GB").0, "2 GB");
        assert_eq!(parse_size("💾 900 MB").1, 900 * 1024 * 1024);
    }

    #[test]
    fn detecta_calidad_y_se_queda_con_la_primera_linea() {
        assert_eq!(quality_of("Pelicula.2160p.HDR"), "2160p");
        assert_eq!(quality_of("Pelicula.4K.Remux"), "2160p");
        assert_eq!(quality_of("Pelicula.1080p"), "1080p");
        assert_eq!(quality_of("Pelicula.DVDRip"), "SD");
        assert_eq!(release_title("Nombre del release\n👤 3", "Torrentio", "", ""), "Nombre del release");
        assert_eq!(release_title("", "Torrentio\n1080p", "", ""), "Torrentio");
        let torz = "💿 REMUX\n📦 98 GB\n📁 Wanted.2008.1080p.BluRay.x264";
        assert_eq!(release_title("", "[TB]", torz, ""), "Wanted.2008.1080p.BluRay.x264");
        assert_eq!(
            release_title("", "[AD]", "", "Wanted.2008.720p.mkv"),
            "Wanted.2008.720p.mkv"
        );
        assert_eq!(parse_size("📦 4.21 GB").0, "4.21 GB");
    }

    #[test]
    fn distingue_castellano_latino_y_vo() {
        assert_eq!(audio_label(audio_flags("Los Vengadores [Castellano DTS]")), "ES");
        assert_eq!(audio_label(audio_flags("Pelicula LATINO 5.1")), "LAT");
        assert_eq!(audio_label(audio_flags("Pelicula.spanish.LAT.1080p")), "LAT");
        assert_eq!(audio_label(audio_flags("Pelicula 1080p BluRay")), "VO");
        assert_eq!(audio_label(audio_flags("Iron.Man.1080p.Wolfmax")), "ES");
        assert_eq!(audio_label(audio_flags("release dontorrent spanish")), "ES");
        assert_eq!(audio_label(audio_flags("🇪🇸 Iron Man")), "ES");
        assert_eq!(audio_label(audio_flags("Iron Man 🇲🇽")), "LAT");
        // «lat» dentro de otra palabra no es latino.
        assert_eq!(audio_label(audio_flags("latest bluray platinum")), "VO");
        // «Español Latinoamericano» es LAT, nunca castellano de España.
        assert_eq!(audio_label(audio_flags("Español Latinoamericano")), "LAT");
        assert_ne!(audio_label(audio_flags("Español Latinoamericano")), "ES");
        assert_eq!(audio_label(audio_flags("Iron.Man.2008.1080p.Cast")), "VO");
        // Calidad o idioma extranjero no es castellano.
        assert_eq!(audio_label(audio_flags("Iron Man (2008) [UKR_ENG] BDRemux 2160p")), "VO");
        assert_eq!(
            audio_label(audio_flags(
                "Iron.Man.2008.UHD.BDRemux.2160p.HDR.AC3.DTS-HD.MA(Rus).TrueHD(Eng)"
            )),
            "VO"
        );
        assert_eq!(
            audio_label(audio_flags("Iron Man (2008) UHDRip 2160p HEVC HDR ITA E-AC3 7.1 ENG")),
            "VO"
        );
        assert_eq!(audio_label(audio_flags("broadcast HDRip")), "VO");
        let stream = serde_json::json!({
            "infoHash": "a".repeat(40),
            "title": "Iron Man 2008 1080p",
            "behaviorHints": { "filename": "Iron.Man.2008.Wolfmax.mkv" }
        });
        let candidate = candidate_of(&stream, None, None, AudioPreference::Any, "TORRENTIO").unwrap();
        assert_eq!(candidate.audio, "ES");
        assert_eq!(candidate.origin, "TORRENTIO");
        let french = audio_flags("The.Avengers.MULTi.VF2.2160p");
        assert_eq!(audio_label(french), "MULTI");
        assert!(!AudioPreference::Castellano.matches(french));
        assert!(!AudioPreference::Vo.matches(french));
        let dual = classify_audio("Show.S01E01.1080p.MULTI", "PEERFLIX");
        assert_eq!(audio_label(dual), "MULTI");
        assert!(!AudioPreference::Castellano.matches(dual));
        let anime = classify_audio("Show.S01E01.1080p.DUAL.nyaasi", "TORRENTIO");
        assert_eq!(audio_label(anime), "MULTI");
        assert_eq!(audio_label(audio_flags("Show.S01E01.1080p.Multi-Audio.Spa")), "ES");
        let playback = serde_json::json!({
            "url": "https://mediafusion.example/playback/abc",
            "title": "Pelicula Castellano 1080p"
        });
        let direct = candidate_of(&playback, None, None, AudioPreference::Any, "MEDIAFUSION").unwrap();
        assert!(direct.info_hash.is_empty());
        assert!(direct.direct_url.contains("/playback/"));
        assert_eq!(direct.audio, "ES");
    }

    #[test]
    fn descarta_ingles_portugues_y_latino_antes_que_el_castellano() {
        assert_eq!(audio_label(audio_flags("Matrix.1999.1080P-Dual-Lat")), "LAT");
        assert_ne!(audio_label(audio_flags("Matrix.1999.1080P-Dual-Lat")), "MULTI");
        assert_ne!(audio_label(audio_flags("Matrix.1999.1080P-Dual-Lat")), "ES");
        assert_eq!(
            audio_label(audio_flags(
                "Matrix (1999) BDRip 1080p Dual Audio - WWW.WOLVERDONFILMES.COM"
            )),
            "MULTI"
        );
        assert_eq!(
            audio_label(audio_flags(
                "The Matrix 1999 UHD Blu-ray 2160p HDR Remux Multi Atmos 7.1-DTOne"
            )),
            "MULTI"
        );
        assert_eq!(
            audio_label(audio_flags(
                "The.Matrix.1999.2160p.YouTubeMovies.WEB-DL.DDP5.1.HDR.VP9-SomniWare.mkv"
            )),
            "VO"
        );
        assert_eq!(
            audio_label(audio_flags(
                "Matrix [4K UHDremux][2160p][HDR][AC3 5.1-DTS 5.1 Castellano True HD 7.1-Ingles+Subs][ES-EN]"
            )),
            "ES"
        );
        assert_eq!(audio_label(audio_flags("space desperate related files movies")), "VO");
        assert_eq!(audio_label(audio_flags("Matrix (1999).avi")), "VO");
    }

    #[test]
    fn los_subtitulos_no_son_castellano_y_el_doblaje_si() {
        assert_eq!(
            audio_label(audio_flags("Movie.2024.1080p.WEB-DL.DDP5.1.English.Spanish.Subs")),
            "VO"
        );
        assert_ne!(
            audio_label(audio_flags("Movie.2024.1080p.WEB-DL.DDP5.1.English.Spanish.Subs")),
            "ES"
        );
        assert_eq!(
            audio_label(audio_flags("Series.S01E01.1080p.BluRay.Multi-Subs.🇬🇧.🇪🇸")),
            "VO"
        );
        assert_ne!(audio_label(audio_flags("Series.S01E01.1080p.BluRay.Multi-Subs.🇬🇧.🇪🇸")), "ES");
        assert_ne!(
            audio_label(audio_flags("Series.S01E01.1080p.BluRay.Multi-Subs.🇬🇧.🇪🇸")),
            "MULTI"
        );
        assert_eq!(
            audio_label(audio_flags("Pelicula.2023.1080p.Dual.Castellano.Latino")),
            "LAT"
        );
        assert_eq!(
            audio_label(audio_flags("Anime.Classic.E01.1080p.Multi-Audio.Spa-Jap-Eng-DragsterPS")),
            "ES"
        );
        assert_eq!(audio_label(audio_flags("Movie.ES.1080p")), "ES");
        assert_eq!(audio_label(audio_flags("Filme.Dublado.Castellano.1080p")), "VO");
        assert_ne!(audio_label(audio_flags("Comes.Series.Episodes.Files.1080p")), "ES");
        assert_eq!(audio_label(audio_flags("Show.LATAM.1080p")), "LAT");
        assert_eq!(audio_label(audio_flags("Show.ESP-LAT.1080p")), "LAT");
        assert_ne!(audio_label(audio_flags("Il.Trono.di.Spade.ITA.Castellano.1080p")), "ES");
        assert_ne!(audio_label(audio_flags("Show.PT-BR.1080p.ComandoTorrents")), "ES");
        assert_ne!(audio_label(audio_flags("Show.Stagi.Italiano.1080p")), "ES");
        assert_eq!(audio_label(audio_flags("Filme.PT.ESP.1080p")), "ES");
        assert_eq!(audio_label(audio_flags("Pelicula.2024.1080p.Subtitulado")), "VO");
        assert_eq!(audio_label(audio_flags("Pelicula.2024.1080p.Subtitulada")), "VO");
        assert_eq!(audio_label(audio_flags("Pelicula.2024.1080p.sub.esp")), "VO");
        assert_eq!(audio_label(audio_flags("Pelicula.2024.VOSE.1080p")), "VO");
        assert_eq!(audio_label(audio_flags("Pelicula.2024.VOS.1080p")), "VO");
        assert_eq!(audio_label(audio_flags("Pelicula.2024.1080p.Subs")), "VO");
        assert_eq!(
            audio_label(audio_flags("Pelicula.Castellano.Ingles.Subtitulado.1080p")),
            "ES"
        );
        assert_eq!(
            audio_label(audio_flags("Pelicula.DUAL.Castellano.Subtitulado.1080p")),
            "ES"
        );
    }

    #[test]
    fn la_nube_exige_titulo_y_episodio() {
        let item = debrid::CloudItem {
            hash: "a".repeat(40),
            name: "Dune.2021.1080p.Castellano.mkv".into(),
            size: 1_000,
            files: vec!["Dune.2021.1080p.Castellano.mkv".into()],
            provider: debrid::Provider::TorBox,
        };
        let aliases = vec!["Dune".into(), "Dune: Parte uno".into()];
        assert!(cloud_item_matches(&item, &aliases, None, None, None));
        let episode = debrid::CloudItem {
            hash: "b".repeat(40),
            name: "The.Bear.S02.COMPLETE".into(),
            size: 1,
            files: vec!["The.Bear.S02E03.mkv".into()],
            provider: debrid::Provider::AllDebrid,
        };
        let show = vec!["The Bear".into()];
        assert!(cloud_item_matches(&episode, &show, Some(2), Some(3), None));
        assert!(!cloud_item_matches(&episode, &show, Some(2), Some(4), None));
        assert!(!cloud_item_matches(&item, &show, None, None, None));
        let candidate = cloud_candidate(item, None, None, AudioPreference::Castellano);
        assert_eq!(candidate.origin, "TorBox Cloud");
        assert!(candidate.cached);
        assert!(score(&candidate) >= 10_000);
    }

    #[test]
    fn la_nube_y_los_packs_ignoran_tildes() {
        assert_eq!(unaccent("Élite"), "elite");
        assert_eq!(unaccent("Canción"), "cancion");
        assert_eq!(unaccent("Ü"), "u");
        let pack = debrid::CloudItem {
            hash: "c".repeat(40),
            name: "Elite.S01.COMPLETE.1080p".into(),
            size: 1,
            files: vec!["Elite.S01E01.Cancion.mkv".into()],
            provider: debrid::Provider::TorBox,
        };
        assert!(cloud_item_matches(&pack, &["Élite".into()], Some(1), Some(1), None));
        assert!(!cloud_item_matches(&pack, &["Élite".into()], Some(1), Some(2), None));
        let movie = debrid::CloudItem {
            hash: "d".repeat(40),
            name: "Cancion.de.Hielo.1080p".into(),
            size: 1,
            files: vec![],
            provider: debrid::Provider::AllDebrid,
        };
        assert!(cloud_item_matches(&movie, &["Canción de Hielo".into()], None, None, None));
        assert_eq!(candidate_origin(&movie), "AllDebrid Cloud");
    }

    #[test]
    fn la_nube_descarta_secuelas_y_packs() {
        let cloud = |name: &str, files: &[&str]| debrid::CloudItem {
            hash: "e".repeat(40),
            name: name.into(),
            size: 1,
            files: files.iter().map(|file| file.to_string()).collect(),
            provider: debrid::Provider::TorBox,
        };
        let avp: Vec<String> = vec!["Alien vs. Predator".into(), "AVP".into()];
        let year = Some(2004);
        assert!(cloud_item_matches(&cloud("Alien.vs.Predator.2004.1080p.Castellano", &[]), &avp, None, None, year));
        assert!(!cloud_item_matches(&cloud("Alien.vs.Predator.2.Requiem.2007.1080p", &[]), &avp, None, None, year));
        assert!(!cloud_item_matches(&cloud("AVP.Requiem.2007.1080p", &[]), &avp, None, None, year));
        let alien: Vec<String> = vec!["Alien".into()];
        assert!(!cloud_item_matches(&cloud("Alien.vs.Predator.2004", &[]), &alien, None, None, Some(1979)));
        let japanese = "\u{30a2}\u{30a4}\u{30a2}\u{30f3}\u{30de}\u{30f3}\u{ff1a}2008";
        let iron: Vec<String> = vec!["Iron Man".into(), japanese.into(), "\u{94a2}\u{94c1}\u{4fa0}".into()];
        assert!(!cloud_item_matches(&cloud("Wanted (Se busca)(2008) BluRay 1080p Castellano 5.1", &[]), &iron, None, None, Some(2008)));
        let year = Some(2008);
        assert!(cloud_item_matches(&cloud("Iron.Man.2008.1080p.Castellano", &[]), &iron, None, None, year));
        assert!(!cloud_item_matches(&cloud("Iron.Man.2.2010.1080p", &[]), &iron, None, None, year));
        assert!(!cloud_item_matches(
            &cloud("Pack.Accion.2008", &["Iron.Man.2008.mkv", "Wanted.2008.mkv"]),
            &iron,
            None,
            None,
            year
        ));
        assert!(!cloud_item_matches(&cloud("Ironmanual.2008", &[]), &iron, None, None, year));
    }

    fn candidate_origin(item: &debrid::CloudItem) -> &'static str {
        cloud_origin(item.provider)
    }

    #[test]
    fn peerflix_en_vo_sale_cuando_se_pide_castellano() {
        let vo = SourceCandidate {
            info_hash: "c".repeat(40),
            title: "Movie.2024.1080p".into(),
            quality: "1080p".into(),
            audio: "VO".into(),
            seeders: 10,
            size: "1 GB".into(),
            size_bytes: 1,
            tracker: String::new(),
            cached: true,
            episode_match: true,
            audio_match: false,
            origin: "PEERFLIX".into(),
            is_pack: false,
            direct_url: String::new(),
            source_type: "torrent".into(),
            debrid: String::new(),
            nzb_url: String::new(),
        };
        let mut rows = vec![vo];
        drop_peerflix_vo(&mut rows, AudioPreference::Castellano);
        assert!(rows.is_empty());
        let mut kept = vec![SourceCandidate {
            origin: "TORRENTIO".into(),
            audio: "VO".into(),
            info_hash: "d".repeat(40),
            title: "x".into(),
            quality: "1080p".into(),
            seeders: 1,
            size: "1 GB".into(),
            size_bytes: 1,
            tracker: String::new(),
            cached: false,
            episode_match: true,
            audio_match: false,
            is_pack: false,
            direct_url: String::new(),
            source_type: "torrent".into(),
            debrid: String::new(),
            nzb_url: String::new(),
        }];
        drop_peerflix_vo(&mut kept, AudioPreference::Castellano);
        assert_eq!(kept.len(), 1);
        drop_peerflix_vo(&mut kept, AudioPreference::Any);
        assert_eq!(kept.len(), 1);
    }

    #[test]
    fn zilean_marca_espanol_y_no_confunde_subtitulos() {
        let hash = "a".repeat(40);
        let row = serde_json::json!({
            "info_hash": hash.to_uppercase(),
            "raw_title": "Dune.2021.1080p.BluRay",
            "size": 2_000_000_000_u64,
            "quality": "1080p",
            "languages": ["en", "es"]
        });
        let candidate = zilean_candidate(&row, None, None, AudioPreference::Castellano).unwrap();
        assert_eq!(candidate.info_hash, hash);
        assert_eq!(candidate.origin, "ZILEAN");
        assert_eq!(candidate.audio, "ES");
        assert_eq!(candidate.quality, "1080p");
        assert!(candidate.size.contains("GB"));
        let subs = serde_json::json!({
            "info_hash": hash,
            "raw_title": "Dune.2021.1080p.Subtitulado",
            "size": 1000,
            "languages": ["spanish"]
        });
        let subtitled = zilean_candidate(&subs, None, None, AudioPreference::Castellano).unwrap();
        assert_eq!(subtitled.audio, "VO");
        assert!(zilean_candidate(&serde_json::json!({"info_hash": "corto", "raw_title": "x"}), None, None, AudioPreference::Any).is_none());
        let series = zilean_endpoint("https://zilean.example/", "tt123", Some(1), Some(3)).unwrap();
        assert!(series.contains("imdbId=tt123"));
        assert!(series.contains("season=1"));
        assert!(series.contains("episode=3"));
    }

    #[test]
    fn una_url_de_play_cuenta_como_enlace_directo() {
        assert!(stream_direct_url("https://addon.example/play/abc"));
        assert!(stream_direct_url("https://addon.example/playback/abc"));
        assert!(stream_direct_url("https://cdn.example/file.mkv"));
        assert!(!stream_direct_url("magnet:?xt=urn:btih:abc"));
        assert!(!stream_direct_url("https://addon.example/manifest.json"));
    }

    fn candidato(json: &str) -> SourceCandidate {
        serde_json::from_str(json).expect("candidato de prueba")
    }

    /// PeLis devuelve el mismo `.mkv` con cinco enlaces `/play/` distintos: es
    /// un solo archivo y debe salir una sola vez.
    #[test]
    fn el_mismo_archivo_servido_por_varios_enlaces_se_lista_una_vez() {
        let uno = candidato(
            r#"{"infoHash":"","title":"Toy.Story.Juguetes.1995.2160p.HDR10.Spanish.DTS.ES.33.76.GB.mkv",
                "quality":"2160p","audio":"ES","seeders":0,"size":"33.76 GB","sizeBytes":36247300837,
                "tracker":"","cached":true,"episodeMatch":true,"audioMatch":true,
                "origin":"PeLis","sourceType":"torrent","debrid":"DIRECT",
                "directUrl":"https://pelis-addon.com/x/play/aaa"}"#,
        );
        let otro = candidato(
            r#"{"infoHash":"","title":"Toy.Story.Juguetes.1995.2160p.HDR10.Spanish.DTS.ES.33.76.GB.mkv",
                "quality":"2160p","audio":"ES","seeders":0,"size":"33.76 GB","sizeBytes":36247300837,
                "tracker":"","cached":true,"episodeMatch":true,"audioMatch":true,
                "origin":"PeLis","sourceType":"torrent","debrid":"DIRECT",
                "directUrl":"https://pelis-addon.com/x/play/bbb"}"#,
        );
        let mut rows = vec![uno, otro];
        dedupe(&mut rows);
        assert_eq!(rows.len(), 1);
    }

    /// Dos 1080p de sitios distintos comparten título y resolución, pero son
    /// archivos diferentes (2,29 GB y 6,98 GB): no se pueden fundir.
    #[test]
    fn dos_releases_del_mismo_titulo_con_tamano_distinto_no_se_funden() {
        let chico = candidato(
            r#"{"infoHash":"","title":"Toy.Story.Juguetes.1995.1080p.Spanish.2.29.GB.mkv",
                "quality":"1080p","audio":"ES","seeders":0,"size":"2.29 GB","sizeBytes":2458238251,
                "tracker":"","cached":false,"episodeMatch":true,"audioMatch":true,
                "origin":"PeLis","sourceType":"torrent","debrid":"DIRECT",
                "directUrl":"https://pelis-addon.com/x/play/ccc"}"#,
        );
        let grande = candidato(
            r#"{"infoHash":"","title":"Toy.Story.Juguetes.1995.1080p.Spanish.6.98.GB.mkv",
                "quality":"1080p","audio":"ES","seeders":0,"size":"6.98 GB","sizeBytes":7497816154,
                "tracker":"","cached":false,"episodeMatch":true,"audioMatch":true,
                "origin":"PeLis","sourceType":"torrent","debrid":"DIRECT",
                "directUrl":"https://pelis-addon.com/x/play/ddd"}"#,
        );
        let mut rows = vec![chico, grande];
        dedupe(&mut rows);
        assert_eq!(rows.len(), 2);
    }

    /// La etiqueta del sitio no forma parte del archivo.
    #[test]
    fn el_nombre_del_sitio_no_cambia_el_archivo() {
        assert_eq!(
            release_fingerprint("Toy.Story.1.[1080p][Castellano][wWw.EliteTorrent.BiZ].mkv"),
            release_fingerprint("Toy.Story.1.[1080p][Castellano].mkv"),
        );
        assert_eq!(
            release_fingerprint("Toy.Story.1080p.Castellano.[www.pctnew.com]"),
            release_fingerprint("Toy.Story.1080p.Castellano"),
        );
    }

    /// `⏳` / «0 fuentes»: el addon avisa de que puede no descargar. El enlace
    /// se lista, pero no se marca como caché instantánea.
    #[test]
    fn el_enlace_sin_fuentes_no_se_anuncia_como_cache() {
        let flojo = serde_json::json!({
            "name": "AD ⏳ SD",
            "description": "🎬 Toy Story (Juguetes)\n🔊 Español\n💾 1.24 GB\n👤 0 fuentes: puede no descargar",
            "url": "https://pelis-addon.com/x/play/eee",
            "behaviorHints": { "filename": "Toy.Story.1995.480p.Spanish.1.24.GB.mkv" }
        });
        let candidate = candidate_of(&flojo, None, None, AudioPreference::Any, "PeLis").unwrap();
        assert!(candidate.direct_url.starts_with("https://pelis-addon.com/"));
        assert_eq!(candidate.debrid, "", "sin fuentes no es DIRECT");
        assert_eq!(candidate.audio, "ES");
    }

    /// El mismo addon con «⚡» sí trae el archivo servido: ese es instantáneo.
    #[test]
    fn el_enlace_servido_se_marca_como_directo() {
        let listo = serde_json::json!({
            "name": "AD ⚡ 1080p",
            "description": "🎬 Toy Story (Juguetes)\n🔊 Español\n💾 7.69 GB",
            "url": "https://pelis-addon.com/x/play/fff",
            "behaviorHints": { "filename": "Toy.Story.1995.1080p.Spanish.7.69.GB.mkv" }
        });
        let candidate = candidate_of(&listo, None, None, AudioPreference::Any, "PeLis").unwrap();
        assert_eq!(candidate.debrid, "DIRECT");
        assert_eq!(candidate.audio, "ES");
    }

    #[test]
    fn prefiere_el_episodio_y_no_el_pack() {
        assert!(episode_match("Serie.S01E03.1080p", 1, 3));
        assert!(episode_match("Serie.1x03.1080p", 1, 3));
        assert!(!episode_match("Serie.S01E04.1080p", 1, 3));
        assert!(!episode_match("Serie.S01.Complete.1080p", 1, 3));
        assert!(!episode_match("Serie.S11E01.1080p", 1, 3));
    }

    #[test]
    fn un_pack_de_temporada_no_es_un_episodio_suelto() {
        assert!(season_pack("Show.S01.COMPLETE.1080p", 1));
        assert!(season_pack("Show.S01.1080p", 1));
        assert!(season_pack("Show.Season.1.1080p", 1));
        assert!(season_pack("Show.Temporada.1.Completa", 1));
        assert!(season_pack("Show.S01E01-E10.1080p", 1));
        assert!(season_pack("Show.1x01-1x10", 1));
        assert!(!season_pack("Show.S01E04.1080p", 1));
        assert!(!season_pack("Show.S01E01.1080p", 1));
        assert!(!season_pack("Show.S02.COMPLETE.1080p", 1));
        assert!(!season_pack("Show.S02E03.1080p", 1));
        assert!(!season_pack("Show.Season.1.Episode.4.1080p", 1));
        let pack = zilean_pack_endpoint("https://zilean.example/", "tt123", 1).unwrap();
        assert!(pack.contains("imdbId=tt123"));
        assert!(pack.contains("season=1"));
        assert!(!pack.contains("episode="));
        let (exact, is_pack) = classify_release("Show.S01E04.mkv", Some(1), Some(4));
        assert!(exact);
        assert!(!is_pack);
        let (not_exact, packed) = classify_release("Show.S01.COMPLETE", Some(1), Some(4));
        assert!(!not_exact);
        assert!(packed);
    }

    #[test]
    fn un_pack_en_castellano_queda_justo_debajo_del_episodio() {
        let base = SourceCandidate {
            info_hash: "0".repeat(40),
            title: "x".into(),
            quality: "1080p".into(),
            audio: "ES".into(),
            seeders: 10,
            size: "1 GB".into(),
            size_bytes: 1024,
            tracker: "t".into(),
            cached: true,
            episode_match: true,
            is_pack: false,
            audio_match: true,
            origin: String::new(),
            direct_url: String::new(),
            source_type: "torrent".into(),
            debrid: String::new(),
            nzb_url: String::new(),
        };
        let mut pack = base.clone();
        pack.episode_match = false;
        pack.is_pack = true;
        assert!(rank(&base) > rank(&pack));
        let mut suelto_sin_cache = base.clone();
        suelto_sin_cache.cached = false;
        suelto_sin_cache.audio = "VO".into();
        suelto_sin_cache.audio_match = false;
        assert!(rank(&pack) > rank(&suelto_sin_cache));
    }

    #[test]
    fn la_cache_de_packs_se_comparte_y_caduca() {
        let dir = std::env::temp_dir().join(format!("trvl-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let episode = cache_path(&dir, "tt1", Some(1), Some(2), false);
        let pack = cache_path(&dir, "tt1", Some(1), None, true);
        assert_ne!(episode, pack);
        assert_eq!(pack, cache_path(&dir, "tt1", Some(1), Some(9), true));
        let row = SourceCandidate {
            info_hash: "a".repeat(40),
            title: "Show.S01.COMPLETE".into(),
            quality: "1080p".into(),
            audio: "ES".into(),
            seeders: 1,
            size: "1 GB".into(),
            size_bytes: 1,
            tracker: "Zilean".into(),
            cached: true,
            episode_match: false,
            is_pack: true,
            audio_match: true,
            origin: "ZILEAN".into(),
            direct_url: String::new(),
            source_type: "torrent".into(),
            debrid: String::new(),
            nzb_url: String::new(),
        };
        write_source_cache(&pack, "huella", &[row.clone()]);
        let hit = read_source_cache(&pack, "huella").expect("pack fresco");
        assert_eq!(hit.len(), 1);
        assert!(!hit[0].cached);
        assert!(hit[0].is_pack);
        // Con otra lista de addons la entrada no vale.
        assert!(read_source_cache(&pack, "otra-huella").is_none());
        assert!(!pack.exists());
        write_source_cache(&pack, "huella", &[row]);
        write_source_cache(&episode, "huella", &[]);
        // Un resultado vacío no se reutiliza como caché: devuelve None (y borra
        // el archivo) para que la búsqueda se vuelva a intentar.
        assert!(read_source_cache(&episode, "huella").is_none());
        let stale = SourceCacheFile {
            saved_at: 1,
            empty: false,
            addons: "huella".into(),
            candidates: Vec::new(),
        };
        std::fs::write(episode.with_file_name("viejo.json"), serde_json::to_vec(&stale).unwrap()).unwrap();
        purge_source_cache(&dir);
        assert!(!episode.with_file_name("viejo.json").exists());
        assert!(pack.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn las_claves_de_debrid_generan_comet_y_torz_sin_mostrarlas() {
        let none = build_auto_stremio_addons(None, None, None, true);
        assert_eq!(none.len(), 1);
        assert_eq!(none[0].url, "https://mediafusion.elfhosted.com");
        let both = build_auto_stremio_addons(Some("tb-key"), Some("ad-key"), Some("alldebrid"), false);
        let comet = both.iter().find(|addon| addon.name == "COMET").unwrap();
        let torz = both.iter().find(|addon| addon.name == "TORZ").unwrap();
        assert!(comet.url.starts_with("https://comet.elfhosted.com/"));
        assert!(torz.url.starts_with("https://stremthru.elfhosted.com/stremio/torz/"));
        assert!(!comet.url.contains("tb-key") && !comet.url.contains("ad-key"));
        assert!(!torz.url.contains("tb-key") && !torz.url.contains("ad-key"));
        let comet_blob = comet.url.rsplit('/').next().unwrap();
        assert!(!comet_blob.contains('+') && !comet_blob.contains('/') && !comet_blob.contains('='));
        let comet_json = String::from_utf8(base64_url_decode(comet_blob)).unwrap();
        assert!(comet_json.contains("\"debridService\":\"alldebrid\""));
        assert!(comet_json.contains("\"cachedOnly\":false"));
        assert!(comet_json.contains("\"preferred\":[\"es\"]"));
        let torz_blob = torz.url.rsplit('/').next().unwrap();
        assert!(!torz_blob.contains('+') && !torz_blob.contains('/') && !torz_blob.contains('='));
        let torz_json = String::from_utf8(base64_url_decode(torz_blob)).unwrap();
        assert_eq!(
            torz_json,
            "{\"indexers\":null,\"stores\":[{\"c\":\"tb\",\"t\":\"tb-key\"},{\"c\":\"ad\",\"t\":\"ad-key\"}],\"cached\":false}"
        );
        let only_tb = build_auto_stremio_addons(Some("tb-key"), None, Some("alldebrid"), false);
        let torz_tb = only_tb.iter().find(|addon| addon.name == "TORZ").unwrap();
        let torz_tb_json = String::from_utf8(base64_url_decode(torz_tb.url.rsplit('/').next().unwrap())).unwrap();
        assert_eq!(
            torz_tb_json,
            "{\"indexers\":null,\"stores\":[{\"c\":\"tb\",\"t\":\"tb-key\"}],\"cached\":false}"
        );
        let comet_tb = String::from_utf8(base64_url_decode(only_tb[0].url.rsplit('/').next().unwrap())).unwrap();
        assert!(comet_tb.contains("\"debridService\":\"torbox\""));
    }

    #[test]
    fn newznab_extrae_el_nzb_y_su_hash() {
        let xml = r#"<rss><channel><item>
            <title><![CDATA[Show.S01E04.1080p.CASTELLANO]]></title>
            <enclosure url="https://idx.example/getnzb/abc.nzb&amp;i=1" length="1000"/>
            <newznab:attr name="size" value="2048"/>
        </item>
        <item>
            <title>Show.S01E04.password</title>
            <link>https://idx.example/x.nzb</link>
            <newznab:attr name="password" value="1"/>
        </item></channel></rss>"#;
        let items = newznab_items(xml);
        assert_eq!(items.len(), 1);
        assert!(items[0].title.contains("CASTELLANO"));
        assert!(items[0].nzb.contains("&i=1"));
        assert_eq!(items[0].size, 2048);
        let candidate = newznab_candidate(items.into_iter().next().unwrap(), Some(1), Some(4), AudioPreference::Castellano).unwrap();
        assert_eq!(candidate.source_type, "usenet");
        assert_eq!(candidate.origin, "TORBOX NEWS");
        assert_eq!(candidate.audio, "ES");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(candidate.info_hash.len(), 32);
        assert!(candidate.nzb_url.starts_with("https://"));
        let url = newznab_endpoint("https://idx.example/api", "secret", "tt123", Some(1), Some(4)).unwrap();
        assert!(url.contains("t=tvsearch"));
        assert!(url.contains("imdbid=123"));
        assert!(url.contains("ep=4"));
        assert!(!url.contains("tt123"));
    }

    #[test]
    fn ordena_cacheado_episodio_idioma_y_calidad() {
        let base = SourceCandidate {
            info_hash: "0".repeat(40),
            title: "x".into(),
            quality: "1080p".into(),
            audio: "VO".into(),
            seeders: 10,
            size: "1 GB".into(),
            size_bytes: 1024,
            tracker: "t".into(),
            cached: false,
            episode_match: true,
            audio_match: false,
            origin: String::new(),
            is_pack: false,
            direct_url: String::new(),
            source_type: "torrent".into(),
            debrid: String::new(),
            nzb_url: String::new(),
        };
        let mut cached = base.clone();
        cached.cached = true;
        assert!(rank(&cached) > rank(&base));

        let mut episode = base.clone();
        episode.episode_match = false;
        assert!(rank(&base) > rank(&episode));

        let mut castellano = base.clone();
        castellano.audio = "ES".into();
        castellano.audio_match = true;
        // El castellano va por delante aunque el otro esté en caché.
        let mut cached_vo = base.clone();
        cached_vo.cached = true;
        assert!(rank(&castellano) > rank(&cached_vo));
        let mut cached_es = castellano.clone();
        cached_es.cached = true;
        assert!(rank(&cached_es) > rank(&castellano));

        let mut preferida = base.clone();
        preferida.audio_match = true;
        assert!(rank(&preferida) > rank(&base));

        let mut cuatro_k = base.clone();
        cuatro_k.quality = "2160p".into();
        assert!(rank(&cuatro_k) > rank(&base));

        // 1080p castellano con 5 seeds por encima de un 2160p VO con 300.
        let mut es_1080 = base.clone();
        es_1080.quality = "1080p".into();
        es_1080.audio = "ES".into();
        es_1080.seeders = 5;
        let mut vo_2160 = base.clone();
        vo_2160.quality = "2160p".into();
        vo_2160.audio = "VO".into();
        vo_2160.seeders = 300;
        assert!(rank(&es_1080) > rank(&vo_2160));
    }

    /// El recorte del backend no puede dejarse una resolución entera fuera: el
    /// panel reparte el cupo por resolución y, sin candidatos en un cubo, se
    /// queda mostrando solo los 2 mejores de 4K.
    #[test]
    fn el_recorte_reparte_entre_resoluciones() {
        let base = SourceCandidate {
            info_hash: "0".repeat(40),
            title: "x".into(),
            quality: "2160p".into(),
            audio: "VO".into(),
            seeders: 10,
            size: "1 GB".into(),
            size_bytes: 1024,
            tracker: "t".into(),
            cached: true,
            episode_match: true,
            audio_match: true,
            origin: String::new(),
            is_pack: false,
            direct_url: String::new(),
            source_type: "torrent".into(),
            debrid: String::new(),
            nzb_url: String::new(),
        };
        // 40 en 4K (van por delante), 4 en 1080p, 3 en 720p y 2 en SD.
        let mut candidates = Vec::new();
        for (quality, count) in [("2160p", 40usize), ("1080p", 4), ("720p", 3), ("SD", 2)] {
            for number in 0..count {
                let mut candidate = base.clone();
                candidate.quality = quality.to_string();
                candidate.seeders = number as u32;
                candidate.info_hash = format!("{:040x}", candidates.len() + 1);
                candidates.push(candidate);
            }
        }
        candidates.sort_by(|a, b| rank(b).cmp(&rank(a)));

        let picked = diversify(candidates, 12);
        // VO/LAT tienen 2 huecos por resolución: 4 cubos × 2 = 8, no se rellena
        // el 4K con lo que sobra de otro cubo.
        assert_eq!(picked.len(), 8);
        let count = |quality: &str| picked.iter().filter(|item| item.quality == quality).count();
        assert_eq!(count("2160p"), 2);
        assert_eq!(count("1080p"), 2);
        assert_eq!(count("720p"), 2);
        assert_eq!(count("SD"), 2);
    }

    #[test]
    fn el_recorte_no_toca_listas_que_caben() {
        let base = SourceCandidate {
            info_hash: "0".repeat(40),
            title: "x".into(),
            quality: "1080p".into(),
            audio: "VO".into(),
            seeders: 1,
            size: "1 GB".into(),
            size_bytes: 1,
            tracker: "t".into(),
            cached: false,
            episode_match: true,
            audio_match: false,
            origin: String::new(),
            is_pack: false,
            direct_url: String::new(),
            source_type: "torrent".into(),
            debrid: String::new(),
            nzb_url: String::new(),
        };
        assert_eq!(diversify(vec![base.clone(), base], 5).len(), 2);
    }

    /// El cupo de una resolución se aplica después de subir el castellano: dos
    /// huecos de 4K no pueden quedarse los dos en VO habiendo ES.
    #[test]
    fn el_cupo_no_esconde_el_castellano() {
        let base = SourceCandidate {
            info_hash: "0".repeat(40),
            title: "x".into(),
            quality: "2160p".into(),
            audio: "VO".into(),
            seeders: 50,
            size: "1 GB".into(),
            size_bytes: 1024,
            tracker: "t".into(),
            cached: true,
            episode_match: true,
            audio_match: false,
            origin: String::new(),
            is_pack: false,
            direct_url: String::new(),
            source_type: "torrent".into(),
            debrid: String::new(),
            nzb_url: String::new(),
        };
        let mut candidates = Vec::new();
        for number in 0..8 {
            let mut candidate = base.clone();
            candidate.seeders = 100 - number;
            candidate.info_hash = format!("{:040x}", number + 1);
            candidates.push(candidate);
        }
        for number in 0..2 {
            let mut candidate = base.clone();
            candidate.audio = "ES".into();
            candidate.cached = false;
            candidate.seeders = number;
            candidate.info_hash = format!("{:040x}", 100 + number);
            candidates.push(candidate);
        }
        candidates.sort_by(|a, b| rank(b).cmp(&rank(a)));
        let picked = diversify(candidates, 2);
        assert!(picked.iter().all(|item| item.audio == "ES"));
    }

    /// Muchos VO de la misma resolución no pueden dejar fuera el castellano.
    #[test]
    fn el_cupo_reserva_es_aunque_haya_muchos_vo() {
        let base = SourceCandidate {
            info_hash: "0".repeat(40),
            title: "x".into(),
            quality: "1080p".into(),
            audio: "VO".into(),
            seeders: 300,
            size: "1 GB".into(),
            size_bytes: 1024,
            tracker: "t".into(),
            cached: false,
            episode_match: true,
            audio_match: false,
            origin: String::new(),
            is_pack: false,
            direct_url: String::new(),
            source_type: "torrent".into(),
            debrid: String::new(),
            nzb_url: String::new(),
        };
        let mut candidates = Vec::new();
        for number in 0..30 {
            let mut candidate = base.clone();
            candidate.seeders = 400 - number;
            candidate.info_hash = format!("{:040x}", number + 1);
            candidates.push(candidate);
        }
        for number in 0..4 {
            let mut candidate = base.clone();
            candidate.audio = "ES".into();
            candidate.seeders = 5;
            candidate.info_hash = format!("{:040x}", 100 + number);
            candidates.push(candidate);
        }
        candidates.sort_by(|a, b| rank(b).cmp(&rank(a)));
        let picked = diversify(candidates, 40);
        let es = picked.iter().filter(|item| item.audio == "ES").count();
        let vo = picked.iter().filter(|item| item.audio == "VO").count();
        assert_eq!(es, 4);
        assert_eq!(vo, OTHER_PER_QUALITY);
        assert!(picked.iter().position(|item| item.audio == "ES") < picked.iter().position(|item| item.audio == "VO"));
    }

    #[test]
    fn normaliza_hashes_y_rechaza_lo_que_no_lo_es() {
        let hash = "913b4fd6a95eb24c59b3afafdb35ccdc49c2887a";
        assert_eq!(normalise_hash(hash).unwrap(), hash);
        assert_eq!(
            normalise_hash(&format!("magnet:?xt=urn:btih:{}&dn=x", hash.to_uppercase())).unwrap(),
            hash
        );
        assert!(normalise_hash("123").is_err());
        assert!(normalise_hash("magnet:?xt=urn:sha1:abc").is_err());
    }

    #[test]
    fn quita_el_articulo_para_encontrar_el_titulo_real() {
        assert_eq!(query_variants("Los Vengadores"), vec!["Los Vengadores", "Vengadores"]);
        assert_eq!(query_variants("Dune"), vec!["Dune"]);
        assert_eq!(query_variants("The Last of Us"), vec!["The Last of Us", "Last of Us"]);
    }

    /// Diagnóstico contra las APIs reales, con las claves del `.env`:
    /// `cargo test --bin Nebula real -- --ignored --nocapture`
    fn claves() -> (String, String) {
        let env = crate::env_config::load();
        let tmdb = env.get("TMDB_API_KEY").map(str::to_string).expect("falta TMDB_API_KEY");
        let torbox = env
            .get("TORBOX_API_KEY")
            .map(str::to_string)
            .expect("falta TORBOX_API_KEY");
        (tmdb, torbox)
    }

    /// Toy Story de verdad, con todos los addons de fábrica: PeLis tiene que
    /// estar en la lista final y por delante del resto.
    ///
    /// `cargo test toy_story -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "habla con TMDB y todos los addons"]
    async fn toy_story_muestra_pelis_arriba() {
        let (tmdb, torbox) = claves();
        let addons: Vec<StreamAddon> = crate::settings::factory_addons()
            .into_iter()
            .map(|addon| StreamAddon { name: addon.name, url: addon.url })
            .collect();
        let options = DiscoverOptions {
            query: "Toy Story".into(),
            year: Some(1995),
            kind: Some("movie".into()),
            season: None,
            episode: None,
            audio: Some("castellano".into()),
            min_seeders: None,
            max_gb: None,
            limit: Some(32),
            force_refresh: Some(true),
        };
        let report = find(&tmdb, &torbox, options, None, None, None, &addons, None, None, Some("torbox"))
            .await
            .expect("buscar fuentes");
        for (index, row) in report.candidates.iter().enumerate() {
            println!(
                "{:>2}. {:<12} {} {:>10} | {}",
                index + 1,
                row.origin,
                row.quality,
                row.size,
                row.title
            );
        }
        assert!(!report.candidates.is_empty());
        assert!(
            report.candidates.iter().any(|row| row.origin == "PELIS"),
            "PeLis no aparece en la lista"
        );
        assert_eq!(report.candidates[0].origin, "PELIS", "PeLis debe ir primero");
    }

    #[tokio::test]
    #[ignore = "llama a TMDB, Torrentio y TorBox"]
    async fn busca_los_vengadores_de_verdad() {
        let (tmdb, torbox) = claves();
        let options = DiscoverOptions {
            query: "Los Vengadores".into(),
            year: Some(2012),
            kind: None,
            season: None,
            episode: None,
            audio: Some("castellano".into()),
            min_seeders: None,
            max_gb: None,
            limit: Some(5),
            force_refresh: None,
        };
        let report = find(&tmdb, &torbox, options, None, None, None, &[], None, None, None).await.expect("buscar fuentes");
        println!(
            "{} ({}) imdb={} | {} candidatos, {} en caché",
            report.title.name,
            report.title.year,
            report.title.imdb_id,
            report.candidates.len(),
            report.cached
        );
        for candidate in &report.candidates {
            println!(
                "  cache={} {} {} {} seeds {} | {}",
                candidate.cached,
                candidate.quality,
                candidate.audio,
                candidate.size,
                candidate.seeders,
                candidate.title
            );
        }
        assert_eq!(report.title.imdb_id, "tt0848228");
        assert!(!report.candidates.is_empty());
    }

    /// Diagnóstico del reparto por resolución contra las APIs reales:
    /// `cargo test --bin Nebula reparto -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "llama a TMDB, Torrentio y TorBox"]
    async fn reparto_real_por_resolucion() {
        let (tmdb, torbox) = claves();
        let options = DiscoverOptions {
            query: "Los Vengadores".into(),
            year: Some(2012),
            kind: None,
            season: None,
            episode: None,
            audio: Some("castellano".into()),
            min_seeders: None,
            max_gb: None,
            // El mismo pool que pide el panel de fuentes.
            limit: Some(32),
            force_refresh: None,
        };
        let report = find(&tmdb, &torbox, options, None, None, None, &[], None, None, None).await.expect("buscar fuentes");
        let count = |quality: &str| {
            report
                .candidates
                .iter()
                .filter(|candidate| candidate.quality == quality)
                .count()
        };
        println!(
            "{} ({}) | pool {} | 2160p={} 1080p={} 720p={} SD={}",
            report.title.name,
            report.title.year,
            report.candidates.len(),
            count("2160p"),
            count("1080p"),
            count("720p"),
            count("SD")
        );
        assert!(report.candidates.len() <= 32);
    }

    #[tokio::test]
    #[ignore = "habla con TorBox y devuelve un enlace CDN real"]
    async fn resuelve_un_hash_cacheado_de_verdad() {
        let (_, torbox) = claves();
        // «The Avengers 2012 Multi Bluray 2160p»: ya está añadido y en caché.
        let hash = "7414bf444c932d7c3ff66eb9353aecf4bd1e4d82";
        let mut notify = |message: &str| println!("  {message}");
        let (stream, _) = resolve(&torbox, hash, true, &mut notify, None, None, None, None).await.expect("resolver");
        println!("{} ({} bytes)", stream.filename, stream.size);
        assert!(stream.url.starts_with("http"));
        assert!(stream.size > 0);
    }
}

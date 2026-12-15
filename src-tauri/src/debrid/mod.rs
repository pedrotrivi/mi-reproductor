//! Resolución de magnets con los tres servicios soportados.
//!
//! Cada proveedor vive en su módulo y comparte aquí los tipos de salida y las
//! heurísticas de «elige el vídeo principal». La API key siempre la inyecta
//! Rust desde el Credential Manager; nunca viaja al webview.
//!
//! - `alldebrid`  · API v4.1, `magnet/upload` → `magnet/status` → `link/unlock`
//! - `realdebrid` · REST 1.0, `torrents/addMagnet` → `torrents/info` → `unrestrict/link`
//! - `torbox`     · v1, `torrents/createtorrent` → `torrents/mylist` → `torrents/requestdl`

mod alldebrid;
mod realdebrid;
mod torbox;

use serde::Serialize;
use std::fmt;

const VIDEO_EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "m4v", "avi", "ts", "m2ts", "mts", "webm", "mov", "wmv", "flv", "mpg", "mpeg",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    AllDebrid,
    RealDebrid,
    TorBox,
}

impl Provider {
    pub const ALL: [Provider; 3] = [Provider::AllDebrid, Provider::RealDebrid, Provider::TorBox];

    /// Id estable: coincide con el id del secreto y con `services.<id>`.
    pub fn id(self) -> &'static str {
        match self {
            Provider::AllDebrid => "alldebrid",
            Provider::RealDebrid => "realdebrid",
            Provider::TorBox => "torbox",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Provider::AllDebrid => "AllDebrid",
            Provider::RealDebrid => "Real-Debrid",
            Provider::TorBox => "TorBox",
        }
    }

    /// Nombre de la variable del `.env` de desarrollo, si la hay.
    pub fn env_keys(self) -> &'static [&'static str] {
        match self {
            Provider::AllDebrid => &["ALLDEBRID_API_KEY"],
            Provider::RealDebrid => &["REALDEBRID_TOKEN", "REAL_DEBRID_TOKEN"],
            Provider::TorBox => &["TORBOX_API_KEY"],
        }
    }

    /// `None` si el id no corresponde a ningún proveedor.
    pub fn from_id(id: &str) -> Option<Self> {
        let id = id.trim();
        Self::ALL.into_iter().find(|provider| provider.id().eq_ignore_ascii_case(id))
    }
}

impl fmt::Display for Provider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

pub struct ResolvedStream {
    pub url: String,
    pub filename: String,
    pub size: u64,
}

/// Enlace de hoster desbloqueado por AllDebrid.
#[derive(Debug, Clone)]
pub struct UnlockedLink {
    /// URL directa de streaming (soporta Range).
    pub url: String,
    /// Nombre más descriptivo encontrado entre el archivo y sus carpetas.
    pub filename: String,
    pub size: u64,
    /// Hoster de origen ("1fichier", "magnet"…), tal cual lo da AllDebrid.
    pub host: String,
    /// Enlaces HLS alternativos, si el hoster los expone.
    pub streams: Vec<String>,
}

/// Fallo al desbloquear un enlace de hoster.
#[derive(Debug, Clone)]
pub struct UnlockError {
    pub code: String,
    pub message: String,
}

impl UnlockError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self { code: code.into(), message: message.into() }
    }

    /// El hoster no está soportado: el enlace se puede reproducir tal cual.
    pub fn unsupported(&self) -> bool {
        matches!(
            self.code.as_str(),
            "LINK_HOST_NOT_SUPPORTED"
                | "LINK_NOT_SUPPORTED"
                | "HOST_NOT_SUPPORTED"
                | "HOSTER_UNSUPPORTED"
        )
    }
}

impl fmt::Display for UnlockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl From<alldebrid::ApiError> for UnlockError {
    fn from(err: alldebrid::ApiError) -> Self {
        Self { code: err.code, message: err.message }
    }
}

/// Cuenta que muestra Ajustes. Nunca incluye la API key.
pub struct Account {
    pub username: String,
    pub email: String,
    /// "Premium", "Gratis" o el plan concreto que devuelva el servicio.
    pub plan: String,
    pub premium: bool,
    /// Caducidad en ISO-8601 UTC, si el servicio la indicia.
    pub expires_at: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct Candidate {
    pub link: String,
    pub size: u64,
    pub name: String,
}

fn client(timeout_secs: u64) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent("TRVideos/0.1")
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .build()
        .map_err(|err| format!("no pude crear el cliente HTTP: {err}"))
}

/// Resuelve un magnet con el proveedor elegido.
pub async fn resolve(
    provider: Provider,
    key: &str,
    magnet: &str,
    notify: &mut (dyn FnMut(&str) + Send),
) -> Result<ResolvedStream, String> {
    if !magnet.trim().to_ascii_lowercase().starts_with("magnet:") {
        return Err("el enlace no empieza por magnet:".into());
    }
    match provider {
        Provider::AllDebrid => alldebrid::Client::new(key)?.resolve(magnet, notify).await,
        Provider::RealDebrid => realdebrid::Client::new(key)?.resolve(magnet, notify).await,
        Provider::TorBox => torbox::Client::new(key)?.resolve(magnet, notify).await,
    }
}

/// Hashes que ya están en la caché de TorBox (los demás no se devuelven).
///
/// Lo usa el buscador de fuentes: permite marcar «se reproduce al instante» sin
/// añadir nada a la cuenta.
pub async fn torbox_usenet_cached_hashes(key: &str, hashes: &[String]) -> Result<Vec<String>, String> {
    if hashes.is_empty() {
        return Ok(Vec::new());
    }
    torbox::Client::new(key)?.usenet_cached_hashes(hashes).await
}

pub async fn torbox_enqueue(key: &str, magnet: &str) -> Result<i64, String> {
    torbox::Client::new(key)?.enqueue(magnet).await
}

pub async fn torbox_enqueue_usenet(key: &str, nzb_url: &str) -> Result<i64, String> {
    torbox::Client::new(key)?.create_usenet(nzb_url, false).await
}

pub async fn torbox_resolve_usenet(
    key: &str,
    nzb_url: &str,
    only_cached: bool,
    notify: &mut (dyn FnMut(&str) + Send),
    season: Option<u32>,
    episode: Option<u32>,
) -> Result<ResolvedStream, String> {
    torbox::Client::new(key)?.resolve_usenet(nzb_url, only_cached, notify, season, episode).await
}

pub async fn alldebrid_enqueue(key: &str, magnet: &str) -> Result<i64, String> {
    alldebrid::Client::new(key)?.enqueue(magnet).await
}

pub async fn torbox_cached_hashes(key: &str, hashes: &[String]) -> Result<Vec<String>, String> {
    if hashes.is_empty() {
        return Ok(Vec::new());
    }
    torbox::Client::new(key)?.cached_hashes(hashes).await
}

/// Hashes que AllDebrid puede reproducir al instante (`magnet/instant`).
pub async fn alldebrid_cached_hashes(key: &str, hashes: &[String]) -> Result<Vec<String>, String> {
    if hashes.is_empty() {
        return Ok(Vec::new());
    }
    alldebrid::Client::new(key)?.cached_hashes(hashes).await
}

/// Torrent ya terminado en la cuenta del usuario (nube de TorBox o AllDebrid).
#[derive(Debug, Clone)]
pub struct CloudItem {
    pub hash: String,
    pub name: String,
    pub size: u64,
    pub files: Vec<String>,
    pub provider: Provider,
}

/// Torrents terminados de la cuenta de TorBox (`mylist` con `download_finished`).
pub async fn torbox_cloud(key: &str) -> Result<Vec<CloudItem>, String> {
    torbox::Client::new(key)?.cloud_items().await
}

/// Magnets en estado Ready de la cuenta de AllDebrid (`magnet/status`).
pub async fn alldebrid_cloud(key: &str) -> Result<Vec<CloudItem>, String> {
    alldebrid::Client::new(key)?.cloud_items().await
}

/// Archivo de vídeo dentro de una descarga de la nube, listo para reproducir.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudFile {
    /// Id que pide el backend para resolver: `file_id` de TorBox o el enlace
    /// interno `l` de AllDebrid.
    pub id: String,
    pub name: String,
    pub size: u64,
}

/// Descarga unificada de la nube Debrid (TorBox torrents/usenet + AllDebrid).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadItem {
    pub id: String,
    /// `"TorBox"` o `"AllDebrid"`.
    pub provider: String,
    /// `"torrent"` o `"usenet"` (siempre `"torrent"` en AllDebrid).
    pub kind: String,
    /// Hash del torrent, si lo hay: permite guardar un magnet estable en el
    /// catálogo en lugar del enlace del CDN, que caduca.
    pub info_hash: String,
    pub name: String,
    pub size_bytes: u64,
    /// De 0.0 a 100.0.
    pub progress: f64,
    pub speed_bytes_sec: u64,
    /// `"downloading"`, `"ready"` o `"error"`.
    pub status: String,
    pub status_label: String,
    pub files: Vec<CloudFile>,
}

/// Descargas de TorBox (torrents y usenet) normalizadas a `DownloadItem`.
pub async fn list_torbox_downloads(key: &str) -> Result<Vec<DownloadItem>, String> {
    torbox::Client::new(key)?.list_downloads().await
}

/// Descargas de AllDebrid (magnets) normalizadas a `DownloadItem`.
pub async fn list_alldebrid_downloads(key: &str) -> Result<Vec<DownloadItem>, String> {
    alldebrid::Client::new(key)?.list_downloads().await
}

/// Enlace directo de un elemento de la nube, listo para `mpv`.
pub async fn resolve_download(
    provider: Provider,
    kind: &str,
    item_id: &str,
    file_id: Option<&str>,
    key: &str,
) -> Result<String, String> {
    match provider {
        Provider::AllDebrid => {
            let file = file_id.ok_or_else(|| "elige un archivo del magnet de AllDebrid".to_string())?;
            alldebrid::Client::new(key)?.resolve_download(file).await
        }
        Provider::TorBox => torbox::Client::new(key)?.resolve_download(kind, item_id, file_id).await,
        Provider::RealDebrid => Err("Real-Debrid todavía no se gestiona en la nube".into()),
    }
}

/// Elimina un elemento de la nube del proveedor indicado.
pub async fn delete_download(
    provider: Provider,
    kind: &str,
    item_id: &str,
    key: &str,
) -> Result<(), String> {
    match provider {
        Provider::AllDebrid => alldebrid::Client::new(key)?.delete_download(item_id).await,
        Provider::TorBox => torbox::Client::new(key)?.delete_download(kind, item_id).await,
        Provider::RealDebrid => Err("Real-Debrid todavía no se gestiona en la nube".into()),
    }
}

/// Resuelve un magnet en AllDebrid solo si `magnet/instant` dice que está listo.
///
/// Si tras subirlo el estado no es Ready, se borra el magnet para no dejar
/// una descarga en la cuenta.
pub async fn alldebrid_resolve_cached(
    key: &str,
    magnet: &str,
    notify: &mut (dyn FnMut(&str) + Send),
    season: Option<u32>,
    episode: Option<u32>,
) -> Result<ResolvedStream, String> {
    if !magnet.trim().to_ascii_lowercase().starts_with("magnet:") {
        return Err("el enlace no empieza por magnet:".into());
    }
    alldebrid::Client::new(key)?.resolve_if_ready(magnet, notify, season, episode).await
}

/// Hashes que ya están en la cuenta de TorBox (`torrents/mylist`).
///
/// El panel de fuentes los excluye antes de aplicar su cupo por resolución:
/// lo que el usuario añadió a mano no se repite como candidato de discover.
pub async fn torbox_account_hashes(key: &str) -> Result<Vec<String>, String> {
    torbox::Client::new(key)?.account_hashes().await
}

/// Resuelve un magnet en TorBox. Con `only_cached` se niega a añadir nada que
/// TorBox no tenga ya descargado, así que no gasta slot ni ancho de banda.
pub async fn torbox_resolve(
    key: &str,
    magnet: &str,
    only_cached: bool,
    notify: &mut (dyn FnMut(&str) + Send),
    season: Option<u32>,
    episode: Option<u32>,
) -> Result<ResolvedStream, String> {
    if !magnet.trim().to_ascii_lowercase().starts_with("magnet:") {
        return Err("el enlace no empieza por magnet:".into());
    }
    torbox::Client::new(key)?.resolve_cached(magnet, only_cached, notify, season, episode).await
}

/// Datos de la cuenta para Ajustes → Servicios.
pub async fn account(provider: Provider, key: &str) -> Result<Account, String> {
    match provider {
        Provider::AllDebrid => alldebrid::Client::new(key)?.account().await,
        Provider::RealDebrid => realdebrid::Client::new(key)?.account().await,
        Provider::TorBox => torbox::Client::new(key)?.account().await,
    }
}

/// Desbloquea un enlace de hoster (1fichier, Mega, Rapidgator…) con el
/// proveedor indicado. Cada servicio tiene su propio flujo:
///
/// - AllDebrid  · `link/unlock` (+ flujo `delayed` para hosters lentos)
/// - Real-Debrid · `unrestrict/link`
/// - TorBox     · `webdl/createwebdownload` → `webdl/requestdl`
pub async fn unlock_hoster_link(
    provider: Provider,
    key: &str,
    link: &str,
) -> Result<UnlockedLink, UnlockError> {
    match provider {
        Provider::AllDebrid => alldebrid::Client::new(key)
            .map_err(|err| UnlockError::new("NO_KEY", err))?
            .unlock_hoster(link)
            .await,
        Provider::RealDebrid => realdebrid::Client::new(key)
            .map_err(|err| UnlockError::new("NO_KEY", err))?
            .unlock_hoster(link)
            .await,
        Provider::TorBox => torbox::Client::new(key)
            .map_err(|err| UnlockError::new("NO_KEY", err))?
            .unlock_hoster(link)
            .await,
    }
}

/// Dominios de páginas de hoster que hay que desbloquear antes de reproducir.
///
/// Solo el dominio exacto (sin `www.`): los enlaces directos de 1fichier viven
/// en subdominios (`a123.1fichier.com`) y ya no necesitan desbloqueo.
///
/// Esta es la **única** lista de hosters del proyecto: la UI no mantiene una
/// copia, pregunta a `detect_link_kind` (ver `classify`).
const HOSTER_PAGES: &[&str] = &[
    "1fichier.com",
    "rapidgator.net",
    "uptobox.com",
    "nitroflare.com",
    "ddownload.com",
    "turbobit.net",
    "k2s.cc",
    "keep2share.cc",
    "mediafire.com",
    "katfile.com",
    "fikper.com",
    "buzzheavier.com",
    "pixeldrain.com",
    "gofile.io",
    "mega.nz",
    "alldebrid.com",
];

/// Qué contiene la caja de texto, para avisar antes de reproducir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    Empty,
    Magnet,
    Hoster,
    Direct,
}

impl LinkKind {
    /// Id estable: coincide con `LinkKind` en `services/debrid.ts`.
    pub fn id(self) -> &'static str {
        match self {
            LinkKind::Empty => "empty",
            LinkKind::Magnet => "magnet",
            LinkKind::Hoster => "hoster",
            LinkKind::Direct => "direct",
        }
    }
}

/// Página de hoster que hay que desbloquear (dominio exacto), o `None` si la
/// URL ya es un enlace directo, una carpeta o algo que no es http(s).
fn hoster_page(url: &str) -> Option<&'static str> {
    let parsed = reqwest::Url::parse(url.trim()).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    // Los enlaces de los CDN usan subdominios (`a123.1fichier.com`,
    // `download1234.mediafire.com`): solo se desbloquea el dominio exacto,
    // quitando el `www.` de cortesía.
    let host = host.trim_start_matches("www.");
    let path = parsed.path().to_ascii_lowercase();
    // MediaFire tiene sus propias reglas: `/file/…` sí, `/folder/…` no.
    if host == "mediafire.com" {
        return mediafire_page(&parsed, &path);
    }
    // Una carpeta de 1fichier se importa, no se reproduce.
    if path.starts_with("/dir/") {
        return None;
    }
    // Un enlace con extensión de vídeo ya es directo.
    if VIDEO_EXTENSIONS.iter().any(|ext| path.ends_with(&format!(".{ext}"))) {
        return None;
    }
    // `alldebrid.com/f/…` es la página de un archivo ya subido al servicio.
    if host == "alldebrid.com" {
        return path.starts_with("/f/").then_some("alldebrid.com");
    }
    HOSTER_PAGES.iter().copied().find(|domain| host == *domain)
}

/// Páginas de MediaFire que hay que desbloquear.
///
/// - Sí: `/file/<quickkey>/…` y `/file_premium/<quickkey>/…` (el enlace clásico
///   `/?<quickkey>` también es un archivo).
/// - No: `/folder/…` (se importa) ni `download*.mediafire.com` (ya es el CDN,
///   que ni siquiera llega aquí porque el host no es exactamente
///   `mediafire.com`).
fn mediafire_page(parsed: &reqwest::Url, path: &str) -> Option<&'static str> {
    if path.starts_with("/folder/") {
        return None;
    }
    let mut parts = path.trim_start_matches('/').split('/');
    if matches!(parts.next(), Some("file" | "file_premium"))
        && parts.next().is_some_and(|key| !key.is_empty())
    {
        return Some("mediafire.com");
    }
    // Enlaces antiguos: `https://www.mediafire.com/?quickkey=…` o `/?<clave>`.
    let named = parsed
        .query_pairs()
        .any(|(key, value)| key.eq_ignore_ascii_case("quickkey") && !value.trim().is_empty());
    if named {
        return Some("mediafire.com");
    }
    let bare = parsed
        .query()
        .is_some_and(|query| !query.is_empty() && !query.contains('=') && query.chars().all(|ch| ch.is_ascii_alphanumeric()));
    bare.then_some("mediafire.com")
}

/// `alldebrid.com` → `alldebrid` (lo que enseña la UI).
fn hoster_label(domain: &str) -> String {
    domain.split('.').next().unwrap_or(domain).to_string()
}

/// Clasifica un enlace escrito por el usuario.
///
/// Es la fuente única que comparten el reproductor (`needs_unlock`) y la UI
/// (comando `detect_link_kind`), de modo que no puedan discrepar.
pub fn classify(url: &str) -> (LinkKind, Option<String>) {
    let text = url.trim();
    if text.is_empty() {
        return (LinkKind::Empty, None);
    }
    if text.to_ascii_lowercase().starts_with("magnet:") {
        return (LinkKind::Magnet, None);
    }
    match hoster_page(text) {
        Some(domain) => (LinkKind::Hoster, Some(hoster_label(domain))),
        None => (LinkKind::Direct, None),
    }
}

/// ¿Es la página de un hoster (y no ya un enlace directo de CDN)?
///
/// Se usa en `player_load` para desbloquear automáticamente con el proveedor
/// activo antes de pasarla al proxy Range.
pub fn needs_unlock(url: &str) -> bool {
    hoster_page(url).is_some()
}

// ---------------------------------------------------------------------------
// Heurísticas compartidas
// ---------------------------------------------------------------------------

pub(crate) fn is_video(name: &str) -> bool {
    name.rsplit_once('.')
        .map(|(_, ext)| VIDEO_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// El vídeo del episodio pedido, o el más pesado si ninguno coincide por nombre.
///
/// Con `season` y `episode` se prefieren coincidencias exactas (`S01E04`, `1x04`,
/// `Cap.104`) y, si no hay, `E04` / `Episodio 4`. Samples y extras no cuentan.
/// Sin episodio se queda el vídeo más grande, como hasta ahora.
pub(crate) fn pick_main(files: &[Candidate], season: Option<u32>, episode: Option<u32>) -> Option<&Candidate> {
    pick_indexed(files, |file| file.name.as_str(), |file| file.size, season, episode)
}

pub(crate) fn pick_indexed<'a, T>(
    files: &'a [T],
    name_of: impl Fn(&T) -> &str,
    size_of: impl Fn(&T) -> u64,
    season: Option<u32>,
    episode: Option<u32>,
) -> Option<&'a T> {
    let videos: Vec<&T> = files.iter().filter(|file| is_video(name_of(file))).collect();
    let pool: Vec<&T> = if videos.is_empty() { files.iter().collect() } else { videos };
    if let (Some(season), Some(episode)) = (season, episode) {
        let mut exact = Vec::new();
        let mut loose = Vec::new();
        for file in &pool {
            if is_extra(name_of(file)) {
                continue;
            }
            match episode_hit(name_of(file), season, episode) {
                EpisodeHit::Exact => exact.push(*file),
                EpisodeHit::Loose => loose.push(*file),
                EpisodeHit::None => {}
            }
        }
        let hits = if exact.is_empty() { loose } else { exact };
        if let Some(best) = hits.into_iter().max_by_key(|file| size_of(file)) {
            return Some(best);
        }
    }
    pool.iter()
        .copied()
        .filter(|file| is_video(name_of(file)) && !is_extra(name_of(file)))
        .max_by_key(|file| size_of(file))
        .or_else(|| pool.into_iter().max_by_key(|file| size_of(file)))
}

enum EpisodeHit {
    Exact,
    Loose,
    None,
}

fn episode_hit(name: &str, season: u32, episode: u32) -> EpisodeHit {
    if is_extra(name) {
        return EpisodeHit::None;
    }
    let upper = name.to_ascii_uppercase();
    if has_sxe(&upper, season, episode) || has_nxn(&upper, season, episode) || has_cap_code(&upper, season, episode) {
        return EpisodeHit::Exact;
    }
    if (has_episode_word(&upper, episode) || has_bare_e(&upper, episode)) && !season_conflict(&upper, season) {
        return EpisodeHit::Loose;
    }
    EpisodeHit::None
}

fn is_extra(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.contains("behind the scenes") || lower.contains("behind.the.scenes") {
        return true;
    }
    for word in ["sample", "trailer", "featurette", "extras", "extra"] {
        if word_at(&lower, word) {
            return true;
        }
    }
    false
}

fn word_at(text: &str, word: &str) -> bool {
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

fn has_sxe(upper: &str, season: u32, episode: u32) -> bool {
    let chars: Vec<char> = upper.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == 'S' {
            let (found_season, next) = read_digits(&chars, index + 1);
            if found_season == Some(season) {
                let after = skip_sep(&chars, next);
                if after < chars.len() && chars[after] == 'E' {
                    if read_digits(&chars, after + 1).0 == Some(episode) {
                        return true;
                    }
                }
            }
        }
        index += 1;
    }
    false
}

fn has_nxn(upper: &str, season: u32, episode: u32) -> bool {
    let chars: Vec<char> = upper.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if chars[index].is_ascii_digit() && (index == 0 || !chars[index - 1].is_ascii_alphanumeric()) {
            let (found_season, next) = read_digits(&chars, index);
            if found_season == Some(season) {
                let after = skip_sep(&chars, next);
                if after < chars.len() && chars[after] == 'X' && read_digits(&chars, after + 1).0 == Some(episode) {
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

fn has_cap_code(upper: &str, season: u32, episode: u32) -> bool {
    for word in ["CAPITULO", "CAPÍTULO", "CAP.", "CAP"] {
        let mut from = 0;
        while let Some(pos) = upper[from..].find(word) {
            let abs = from + pos;
            let end = abs + word.len();
            let before = abs == 0 || !upper.as_bytes()[abs - 1].is_ascii_alphanumeric();
            let boundary = word != "CAP" || end >= upper.len() || !upper.as_bytes()[end].is_ascii_alphanumeric();
            if before && boundary {
                let rest = upper[end..].trim_start_matches(|ch: char| matches!(ch, '.' | '_' | ' ' | '-'));
                if let Some(number) = leading_u32(rest) {
                    if number >= 100 && number / 100 == season && number % 100 == episode {
                        return true;
                    }
                    if number < 100 && number == episode && !season_conflict(upper, season) {
                        return true;
                    }
                }
            }
            from = end;
        }
    }
    false
}

fn has_episode_word(upper: &str, episode: u32) -> bool {
    for word in ["EPISODIO", "EPISODE", "EP.", "EP"] {
        let mut from = 0;
        while let Some(pos) = upper[from..].find(word) {
            let abs = from + pos;
            let end = abs + word.len();
            let before = abs == 0 || !upper.as_bytes()[abs - 1].is_ascii_alphanumeric();
            let boundary = !matches!(word, "EP") || end >= upper.len() || !upper.as_bytes()[end].is_ascii_alphanumeric();
            if before && boundary {
                let rest = upper[end..].trim_start_matches(|ch: char| matches!(ch, '.' | '_' | ' ' | '-'));
                if leading_u32(rest) == Some(episode) {
                    return true;
                }
            }
            from = end;
        }
    }
    false
}

fn has_bare_e(upper: &str, episode: u32) -> bool {
    let chars: Vec<char> = upper.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == 'E' && (index == 0 || !chars[index - 1].is_ascii_alphanumeric()) {
            if read_digits(&chars, index + 1).0 == Some(episode) {
                return true;
            }
        }
        index += 1;
    }
    false
}

fn season_conflict(upper: &str, season: u32) -> bool {
    let chars: Vec<char> = upper.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == 'S' {
            if let (Some(found), _) = read_digits(&chars, index + 1) {
                if found != season && found < 100 {
                    return true;
                }
            }
        }
        index += 1;
    }
    for word in ["SEASON", "TEMPORADA"] {
        let mut from = 0;
        while let Some(pos) = upper[from..].find(word) {
            let end = from + pos + word.len();
            let rest = upper[end..].trim_start_matches(|ch: char| matches!(ch, '.' | '_' | ' ' | '-'));
            if let Some(found) = leading_u32(rest) {
                if found != season {
                    return true;
                }
            }
            from = end;
        }
    }
    false
}

fn skip_sep(chars: &[char], mut index: usize) -> usize {
    while index < chars.len() && matches!(chars[index], '.' | '_' | ' ' | '-') {
        index += 1;
    }
    index
}

fn read_digits(chars: &[char], start: usize) -> (Option<u32>, usize) {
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

fn leading_u32(text: &str) -> Option<u32> {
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

pub(crate) fn display_name(file: &Candidate) -> &str {
    if file.name.is_empty() {
        "el archivo principal"
    } else {
        &file.name
    }
}

/// `/Carpeta/Pelicula.mkv` → `Pelicula.mkv`.
pub(crate) fn base_name(path: &str) -> String {
    path.rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .trim()
        .to_string()
}

/// Porcentaje de descarga a partir de un float 0..1 o 0..100.
pub(crate) fn percent(value: f64) -> Option<f64> {
    if !value.is_finite() || value < 0.0 {
        return None;
    }
    let scaled = if value <= 1.0 { value * 100.0 } else { value };
    Some(scaled.clamp(0.0, 100.0))
}

/// Segundos UNIX a ISO-8601 UTC (`2026-01-01T00:00:00Z`).
pub(crate) fn iso_from_unix(ts: i64) -> String {
    let days = ts.div_euclid(86_400);
    let secs = ts.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

/// Algoritmo de Howard Hinnant: días desde 1970-01-01 a fecha civil.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { y + 1 } else { y }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_ids_de_proveedor_son_estables_y_reversibles() {
        for provider in Provider::ALL {
            assert_eq!(Provider::from_id(provider.id()), Some(provider));
        }
        assert_eq!(Provider::from_id("  RealDebrid "), Some(Provider::RealDebrid));
        assert_eq!(Provider::from_id("alldebrid"), Some(Provider::AllDebrid));
        assert_eq!(Provider::from_id("premiumize"), None);
    }

    #[test]
    fn elige_el_video_mas_pesado_ignorando_extras() {
        let files = vec![
            Candidate { link: "srt".into(), size: 900_000, name: "Pelicula.srt".into() },
            Candidate { link: "sample".into(), size: 4_000, name: "sample.mkv".into() },
            Candidate { link: "main".into(), size: 42_000_000_000, name: "Pelicula.2160p.mkv".into() },
        ];
        assert_eq!(pick_main(&files, None, None).unwrap().link, "main");
        let pack = vec![
            Candidate { link: "e01".into(), size: 9_000, name: "Show.S01E01.1080p.mkv".into() },
            Candidate { link: "e04".into(), size: 4_000, name: "Show.S01E04.1080p.mkv".into() },
            Candidate { link: "sample".into(), size: 8_000, name: "sample.S01E04.mkv".into() },
            Candidate { link: "cap".into(), size: 1_000, name: "Show.Cap.104.mkv".into() },
        ];
        assert_eq!(pick_main(&pack, Some(1), Some(4)).unwrap().link, "e04");
        let loose = vec![
            Candidate { link: "big".into(), size: 9_000, name: "Show.S01E01.mkv".into() },
            Candidate { link: "ep".into(), size: 2_000, name: "Episodio 4.mkv".into() },
        ];
        assert_eq!(pick_main(&loose, Some(1), Some(4)).unwrap().link, "ep");
        let fallback = vec![
            Candidate { link: "a".into(), size: 1, name: "Show.S01E01.mkv".into() },
            Candidate { link: "b".into(), size: 5, name: "Show.S01E02.mkv".into() },
        ];
        assert_eq!(pick_main(&fallback, Some(1), Some(4)).unwrap().link, "b");
    }

    #[test]
    fn convierte_unix_a_iso() {
        assert_eq!(iso_from_unix(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_from_unix(1_767_225_600), "2026-01-01T00:00:00Z");
        assert_eq!(iso_from_unix(1_767_225_600 + 3_661), "2026-01-01T01:01:01Z");
    }

    #[test]
    fn normaliza_porcentajes_de_progreso() {
        assert_eq!(percent(0.5), Some(50.0));
        assert_eq!(percent(50.0), Some(50.0));
        assert_eq!(percent(1.0), Some(100.0));
        assert_eq!(percent(-1.0), None);
        assert_eq!(percent(f64::NAN), None);
    }

    #[test]
    fn extrae_el_nombre_del_archivo_de_rutas_con_barras() {
        assert_eq!(base_name("/Carpeta/Pelicula.mkv"), "Pelicula.mkv");
        assert_eq!(base_name("C:\\Carpeta\\Pelicula.mkv"), "Pelicula.mkv");
        assert_eq!(base_name("Suelto.mp4"), "Suelto.mp4");
    }

    #[test]
    fn solo_los_hosters_no_soportados_permiten_reproducir_tal_cual() {
        let unsupported = UnlockError::new("LINK_HOST_NOT_SUPPORTED", "");
        let down = UnlockError::new("LINK_DOWN", "");
        assert!(unsupported.unsupported());
        assert!(!down.unsupported());
        assert!(down.to_string().contains("LINK_DOWN"));
        assert!(UnlockError::new("HOSTER_UNSUPPORTED", "").unsupported());
    }

    #[test]
    fn distingue_paginas_de_hoster_de_enlaces_directos() {
        assert!(needs_unlock("https://1fichier.com/?abc123"));
        assert!(needs_unlock("https://www.rapidgator.net/file/xyz/peli.mkv.html"));
        assert!(needs_unlock("https://alldebrid.com/f/abc"));
        assert!(needs_unlock("https://ddownload.com/abc123"));

        // Ya desbloqueados o directos: no se vuelven a tocar.
        assert!(!needs_unlock("https://a123.1fichier.com/peli.mkv"));
        assert!(!needs_unlock("https://real-debrid.com/d/ABCDEF"));
        assert!(!needs_unlock("https://alldebrid.com/d/ABCDEF"));
        assert!(!needs_unlock("https://cdn.example.com/video.m3u8"));
        // Una carpeta se importa, no se reproduce.
        assert!(!needs_unlock("https://1fichier.com/dir/abc"));
        assert!(!needs_unlock(r"C:\pelis\peli.mkv"));
        assert!(!needs_unlock("magnet:?xt=urn:btih:abc"));
        // El CDN de un proveedor ya es el archivo: pedirle a AllDebrid que lo
        // desbloquee devolvía una respuesta vacía y el enlace no se abría.
        assert!(!needs_unlock(
            "https://c5d6e7.debrid.it/dl/5g310f23d4e/Alien%20vs.%20Predator%204Kreescalado2160.pctmix.com.mkv"
        ));
    }

    #[test]
    fn mediafire_solo_desbloquea_paginas_de_archivo() {
        // Páginas de archivo: sí.
        assert!(needs_unlock("https://www.mediafire.com/file/abc123/peli.mkv/file"));
        assert!(needs_unlock("https://mediafire.com/file/abc123/peli.mkv/file"));
        assert!(needs_unlock("https://www.mediafire.com/file_premium/abc123/peli.mkv/file"));
        // Enlaces antiguos con el quickkey en la query.
        assert!(needs_unlock("https://www.mediafire.com/?quickkey=abc123"));
        assert!(needs_unlock("https://www.mediafire.com/?abc123def"));

        // Carpetas y CDN directo: no.
        assert!(!needs_unlock("https://www.mediafire.com/folder/abc123/Temporada-1"));
        assert!(!needs_unlock("https://download1234.mediafire.com/abc123/peli.mkv"));
        assert!(!needs_unlock("https://download.mediafire.com/abc/file.mp4"));
        // Una página sin clave tampoco es un archivo.
        assert!(!needs_unlock("https://www.mediafire.com/file/"));
        assert_eq!(
            classify("https://www.mediafire.com/file/abc123/peli.mkv/file"),
            (LinkKind::Hoster, Some("mediafire".to_string()))
        );
    }

    #[test]
    fn clasifica_lo_mismo_que_needs_unlock() {
        assert_eq!(classify("  ").0, LinkKind::Empty);
        assert_eq!(classify("magnet:?xt=urn:btih:abc").0, LinkKind::Magnet);
        assert_eq!(classify("https://1fichier.com/?abc").0, LinkKind::Hoster);
        assert_eq!(classify("https://www.rapidgator.net/file/x").1.as_deref(), Some("rapidgator"));
        assert_eq!(classify("https://alldebrid.com/f/abc").0, LinkKind::Hoster);
        assert_eq!(classify("https://alldebrid.com/d/ABCDEF").0, LinkKind::Direct);
        assert_eq!(classify("https://cdn.example.com/video.m3u8").0, LinkKind::Direct);
        assert_eq!(classify(r"C:\pelis\peli.mkv").0, LinkKind::Direct);
        assert_eq!(classify("magnet:").0.id(), "magnet");
        assert_eq!(LinkKind::Hoster.id(), "hoster");
    }
}

//! Preferencias por usuario de Windows, sin secretos.
//!
//! Se guardan en `app_config_dir()/settings.json` (en Windows,
//! `%APPDATA%\com.trvideos.desktop`). Las API keys viven en `secrets.rs`.
//! La escritura es atómica (temporal + rename) para no dejar un JSON a medias.
//!
//! Una build de desarrollo usa `settings.dev.json` y no hereda el fichero de
//! la app instalada ni el de `com.mireproductor.app`.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

pub const MAX_CATALOGS: usize = 20;
pub const CACHE_MIN_MIB: u32 = 64;
pub const CACHE_MAX_MIB: u32 = 2048;

/// Formato de `settings.json`. Se sube al migrar valores por defecto.
///
/// - v2: el passthrough S/PDIF arranca desactivado. Con él activo y un AVR que
///   no acepta bitstream, mpv decodifica pero deja el vídeo clavado en 0:00
///   (visto con pistas DTS de remux 4K). Ahora es opt-in desde Ajustes.
/// - v3: el passthrough pasa a ser un modo dentro de `speakerLayout`; se añade
///   la ecualización por defecto (`eqPreset`).
/// - v4: PeLis (castellano de España) entra en los addons de fábrica.
/// - v5: `maxPlaybackQuality` (Modo Ahorro de Datos) con `auto` por defecto.
pub const SETTINGS_VERSION: u32 = 6;

/// Techo de resolución sin límite: la fuente de más calidad disponible.
pub const PLAYBACK_QUALITY_AUTO: &str = "auto";
/// Techos admitidos por el Modo Ahorro de Datos.
pub const PLAYBACK_QUALITIES: [&str; 3] = [PLAYBACK_QUALITY_AUTO, "1080p", "720p"];

/// Addon PeLis de fábrica: películas, series y animes en castellano de España.
/// La URL lleva el token del addon (es quien pide los enlaces al debrid).
pub const FACTORY_PELIS_ADDON: &str = "https://pelis-addon.com/HYRcTBWOTJMBesSmiTSc2XXC";

/// Addons Stremio extra que la app trae de fábrica.
///
/// En PC, Comet, Torz y MediaFusion se consultan solos (`build_auto_stremio_addons`)
/// cuando hay debrid, así que aquí solo va lo que no es automático.
pub fn factory_addons() -> Vec<ExtraAddon> {
    vec![ExtraAddon {
        name: "PeLis".into(),
        url: FACTORY_PELIS_ADDON.to_string(),
        enabled: true,
    }]
}

/// Salidas de audio posibles. El orden es el que ve el usuario en Ajustes.
pub const SPEAKER_LAYOUTS: [&str; 5] = ["auto", "stereo", "5.1", "7.1", "passthrough"];
/// Presets de ecualización disponibles en libavfilter.
pub const EQ_PRESETS: [&str; 4] = ["standard", "cinema", "voice", "music"];

pub const SPEAKER_AUTO: &str = "auto";
pub const SPEAKER_PASSTHROUGH: &str = "passthrough";
pub const EQ_STANDARD: &str = "standard";

/// Modos de exclusividad WASAPI de la salida de audio.
pub const AUDIO_EXCLUSIVE_MODES: [&str; 3] = ["auto", "always", "never"];
pub const AUDIO_EXCLUSIVE_AUTO: &str = "auto";

pub const DEFAULT_AUDIO_LANG: &str = "es-ES,spa,es,castellano,spanish";
pub const DEFAULT_SUB_LANG: &str = "es-ES,spa,es,castellano,spanish";
/// `""` = el dispositivo de salida que Windows tenga por defecto.
pub const DEFAULT_AUDIO_DEVICE: &str = "";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub version: u32,
    /// `true` hasta que el usuario termina (o salta) la bienvenida.
    pub first_run: bool,
    pub services: Services,
    pub player: PlayerPrefs,
    /// Orígenes de catálogo JSON que el usuario ha añadido.
    pub catalogs: Vec<CatalogProfile>,
    /// Catálogo Nebula (NBX → SQLite), estilo addon Kodi.
    pub nebula: NebulaSettings,
}

/// Sincronización NBX y resolución `nebula://` al reproducir.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NebulaSettings {
    pub enabled: bool,
    /// Ruta local a `sync.json` (huella, espejos, URL de clave diaria).
    pub sync_json_path: String,
    /// Sustituye el campo `r` del bootstrap si no está vacío.
    pub resolver_url: String,
}

impl Default for NebulaSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            sync_json_path: String::new(),
            resolver_url: String::new(),
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            first_run: true,
            services: Services::default(),
            player: PlayerPrefs::default(),
            catalogs: Vec::new(),
            nebula: NebulaSettings::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Services {
    pub alldebrid: ServiceToggle,
    pub realdebrid: ServiceToggle,
    pub torbox: ServiceToggle,
    /// Qué servicio resuelve los magnets cuando hay varios conectados.
    pub debrid: DebridPrefs,
    pub tmdb: ServiceToggle,
    /// Base del addon MediaFusion (`https://…`), sin `/stream/…`. Vacía = la instancia pública.
    pub mediafusion_url: String,
    /// Base de AIOStreams (`https://…`). Vacía = no se consulta.
    pub aiostreams_url: String,
    /// Base de una instancia Zilean (`https://…`), sin `/dmm/filtered`. Vacía = no se consulta.
    pub zilean_url: String,
    /// Base Newznab (`https://…/api`). La API key vive en el Credential Manager.
    pub newznab_url: String,
    /// Addons Stremio extra (Comet, Torz, AIOStreams, Sootio…). La URL es la base, sin `/stream/…`.
    pub extra_stremio_addons: Vec<ExtraAddon>,
    /// Client id público de Trakt. El access token es el secreto `trakt`.
    pub trakt: TraktPrefs,
}

impl Default for Services {
    fn default() -> Self {
        Self {
            alldebrid: ServiceToggle::default(),
            realdebrid: ServiceToggle::default(),
            torbox: ServiceToggle::default(),
            debrid: DebridPrefs::default(),
            tmdb: ServiceToggle::default(),
            mediafusion_url: String::new(),
            aiostreams_url: String::new(),
            zilean_url: String::new(),
            newznab_url: String::new(),
            // Un PC recién instalado ya busca en PeLis sin pasar por Ajustes.
            extra_stremio_addons: factory_addons(),
            trakt: TraktPrefs::default(),
        }
    }
}

/// Cuenta de Trakt para el scrobble y «seguir viendo». Vacía = no se sincroniza.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TraktPrefs {
    pub enabled: bool,
    pub client_id: String,
}

impl Default for TraktPrefs {
    fn default() -> Self {
        Self { enabled: false, client_id: String::new() }
    }
}

/// Addon Stremio que el usuario pega en Ajustes. `url` es la base del manifest.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ExtraAddon {
    pub name: String,
    pub url: String,
    pub enabled: bool,
}

impl Default for ExtraAddon {
    fn default() -> Self {
        Self { name: String::new(), url: String::new(), enabled: true }
    }
}

/// Quita `/manifest.json` (y la barra final) para poder pedir `/stream/…`.
pub fn normalize_stremio_base(url: &str) -> String {
    let mut text = url.trim().to_string();
    if let Some(query) = text.find(['?', '#']) {
        text.truncate(query);
    }
    let mut text = text.trim().trim_end_matches('/').to_string();
    let lower = text.to_ascii_lowercase();
    if let Some(index) = lower.rfind("/manifest.json") {
        text.truncate(index);
    }
    text.trim().trim_end_matches('/').to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DebridPrefs {
    /// Id del proveedor: `alldebrid`, `realdebrid` o `torbox`.
    pub active: String,
}

impl Default for DebridPrefs {
    fn default() -> Self {
        Self { active: "alldebrid".to_string() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ServiceToggle {
    pub enabled: bool,
}

impl Default for ServiceToggle {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlayerPrefs {
    /// Heredado de v2. Se deriva de `speaker_layout` en `sanitize` para que no
    /// puedan contradecirse (el OSD y el backend leen un único estado).
    pub passthrough: bool,
    /// `auto`, `stereo`, `5.1`, `7.1` o `passthrough`.
    pub speaker_layout: String,
    /// `standard`, `cinema`, `voice` o `music`.
    pub eq_preset: String,
    /// `auto` (exclusivo solo en passthrough), `always` o `never`.
    pub audio_exclusive: String,
    pub hardware_decoding: bool,
    pub cache_mib: u32,
    pub audio_lang: String,
    pub sub_lang: String,
    /// Dispositivo de salida de audio (`""` = el de Windows). Valores posibles
    /// vienen de `mpv audio-device-list`: por ejemplo el HDMI de la GPU o la TV.
    pub audio_device: String,
    /// Al pulsar Reproducir, lanza la mejor fuente ES en caché (1080p/2160p).
    #[serde(default)]
    pub autoplay_best_es: bool,
    /// Techo de resolución del Modo Ahorro de Datos: `auto`, `1080p` o `720p`.
    /// Con `1080p`/`720p` la app no elige fuentes por encima y mpv adelanta
    /// menos datos (`demuxer-max-bytes` y `demuxer-readahead-secs` recortados).
    #[serde(default)]
    pub max_playback_quality: String,
}

impl Default for PlayerPrefs {
    fn default() -> Self {
        Self {
            passthrough: false,
            speaker_layout: SPEAKER_AUTO.to_string(),
            eq_preset: EQ_STANDARD.to_string(),
            audio_exclusive: AUDIO_EXCLUSIVE_AUTO.to_string(),
            hardware_decoding: true,
            cache_mib: 512,
            audio_lang: DEFAULT_AUDIO_LANG.to_string(),
            sub_lang: DEFAULT_SUB_LANG.to_string(),
            audio_device: DEFAULT_AUDIO_DEVICE.to_string(),
            autoplay_best_es: false,
            max_playback_quality: PLAYBACK_QUALITY_AUTO.to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogProfile {
    pub id: String,
    pub url: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub enabled: bool,
}

impl Settings {
    /// Deja la lista de addons con los de fábrica dentro, siempre.
    ///
    /// Las migraciones por número de versión no bastan: un archivo puede
    /// haberse guardado ya con la versión nueva pero sin el addon (por ejemplo
    /// si el cupo de `MAX_ADDONS` lo recortó, o si el webview guardó su propia
    /// lista). Se miran las URLs y los que falten se ponen **al principio**,
    /// para que el cupo no los tire.
    fn ensure_factory_addons(&mut self) {
        let factory = factory_addons();
        let normalise = |url: &str| url.trim().trim_end_matches('/').to_ascii_lowercase();

        // Un addon de fábrica guardado con el nombre en blanco (pasa al pegarlo
        // a mano en Ajustes) se queda con su nombre propio.
        for addon in self.services.extra_stremio_addons.iter_mut() {
            if addon.name.trim().is_empty() {
                if let Some(known) = factory.iter().find(|known| normalise(&known.url) == normalise(&addon.url)) {
                    addon.name = known.name.clone();
                }
            }
        }

        let mut present: std::collections::HashSet<String> = self
            .services
            .extra_stremio_addons
            .iter()
            .map(|addon| normalise(&addon.url))
            .collect();
        let missing: Vec<ExtraAddon> = factory
            .into_iter()
            .filter(|addon| present.insert(normalise(&addon.url)))
            .collect();
        if missing.is_empty() {
            return;
        }
        let mut merged = missing;
        merged.append(&mut self.services.extra_stremio_addons);
        self.services.extra_stremio_addons = merged;
    }

    /// Normaliza lo que llega del webview: nada de valores absurdos en disco.
    pub fn sanitize(&mut self) {
        // Un guardado del webview no debe rebajar la versión: eso volvería a
        // aplicar migraciones ya hechas en el siguiente arranque.
        self.version = SETTINGS_VERSION;
        self.player.cache_mib = self.player.cache_mib.clamp(CACHE_MIN_MIB, CACHE_MAX_MIB);
        self.player.speaker_layout =
            pick(&self.player.speaker_layout, &SPEAKER_LAYOUTS, SPEAKER_AUTO);
        self.player.eq_preset = pick(&self.player.eq_preset, &EQ_PRESETS, EQ_STANDARD);
        self.player.audio_exclusive =
            pick(&self.player.audio_exclusive, &AUDIO_EXCLUSIVE_MODES, AUDIO_EXCLUSIVE_AUTO);
        // `passthrough` es un alias heredado: una sola fuente de verdad.
        self.player.passthrough = self.player.speaker_layout == SPEAKER_PASSTHROUGH;
        self.player.audio_lang = clean_list(&self.player.audio_lang, DEFAULT_AUDIO_LANG);
        self.player.sub_lang = clean_list(&self.player.sub_lang, DEFAULT_SUB_LANG);
        // Techo de resolución: un valor desconocido vuelve a `auto` (sin límite).
        self.player.max_playback_quality = pick(
            &self.player.max_playback_quality,
            &PLAYBACK_QUALITIES,
            PLAYBACK_QUALITY_AUTO,
        );
        // El nombre de dispositivo es texto libre: se recorta el sobrante y se
        // quita el prefijo "{0.0.0.00000000}." que traen los IDs de endpoint de
        // versiones anteriores, para que coincida con lo que lista `audio_devices`.
        self.player.audio_device =
            normalize_audio_device(self.player.audio_device.trim());

        // Un proveedor desconocido en disco vuelve al valor por defecto.
        let active = self.services.debrid.active.trim().to_ascii_lowercase();
        self.services.debrid.active = if crate::debrid::Provider::from_id(&active).is_some() {
            active
        } else {
            DebridPrefs::default().active
        };

        self.services.mediafusion_url = normalize_stremio_base(&self.services.mediafusion_url);
        self.services.aiostreams_url = normalize_stremio_base(&self.services.aiostreams_url);
        self.services.zilean_url = http_base(&self.services.zilean_url);
        self.services.newznab_url = http_base(&self.services.newznab_url);
        self.services.trakt.client_id = self
            .services
            .trakt
            .client_id
            .trim()
            .chars()
            .filter(|ch| ch.is_ascii_alphanumeric())
            .take(80)
            .collect();
        // Antes de sanear: así el cupo de `MAX_ADDONS` no puede dejarlos fuera,
        // y un PeLis pegado a mano sin nombre recupera el suyo.
        self.ensure_factory_addons();
        self.services.extra_stremio_addons = sanitize_addons(self.services.extra_stremio_addons.drain(..));

        let mut seen = std::collections::HashSet::new();
        let mut catalogs = Vec::new();
        for profile in self.catalogs.drain(..) {
            let url = profile.url.trim().to_string();
            if url.is_empty() || !seen.insert(url.clone()) {
                continue;
            }
            catalogs.push(CatalogProfile {
                id: if profile.id.trim().is_empty() {
                    slug(&url)
                } else {
                    profile.id.trim().to_string()
                },
                label: profile.label.trim().to_string(),
                enabled: profile.enabled,
                url,
            });
            if catalogs.len() >= MAX_CATALOGS {
                break;
            }
        }
        self.catalogs = catalogs;

        self.nebula.sync_json_path = self.nebula.sync_json_path.trim().to_string();
        self.nebula.resolver_url = http_base(&self.nebula.resolver_url);
    }
}

const MAX_ADDONS: usize = 12;

fn http_base(url: &str) -> String {
    let text = normalize_stremio_base(url);
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        text
    } else {
        String::new()
    }
}

fn sanitize_addons(addons: impl Iterator<Item = ExtraAddon>) -> Vec<ExtraAddon> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for addon in addons {
        let url = http_base(&addon.url);
        if url.is_empty() || !seen.insert(url.to_ascii_lowercase()) {
            continue;
        }
        out.push(ExtraAddon {
            name: addon.name.trim().chars().take(40).collect(),
            url,
            enabled: addon.enabled,
        });
        if out.len() >= MAX_ADDONS {
            break;
        }
    }
    out
}

/// Ids de catálogos que estaban antes y ya no están (para borrar sus secretos).
pub fn removed_catalog_ids(old: &[CatalogProfile], new: &[CatalogProfile]) -> Vec<String> {
    let keep: std::collections::HashSet<&str> =
        new.iter().map(|profile| profile.id.as_str()).collect();
    old.iter()
        .filter(|profile| !keep.contains(profile.id.as_str()))
        .map(|profile| profile.id.clone())
        .collect()
}

/// Normaliza el id de dispositivo de audio: quita el prefijo
/// `{0.0.0.00000000}.` de los endpoints WASAPI (lo añade Windows en el
/// `IMMDevice::GetId` y no forma parte del id que usa mpv en `audio-device`).
pub fn normalize_audio_device(value: &str) -> String {
    value
        .strip_prefix("{0.0.0.00000000}.")
        .map(str::to_string)
        .unwrap_or_else(|| value.to_string())
}

fn clean_list(value: &str, fallback: &str) -> String {
    let cleaned: Vec<&str> = value
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    if cleaned.is_empty() {
        fallback.to_string()
    } else {
        cleaned.join(",")
    }
}

/// Valor de una lista blanca, normalizado; cualquier otra cosa cae al defecto.
fn pick(value: &str, allowed: &[&str], fallback: &str) -> String {
    let clean = value.trim().to_ascii_lowercase();
    if allowed.contains(&clean.as_str()) {
        clean
    } else {
        fallback.to_string()
    }
}

fn slug(value: &str) -> String {
    let tail = value.rsplit('/').find(|part| !part.is_empty()).unwrap_or(value);
    let slug: String = tail
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(24)
        .collect::<String>()
        .to_ascii_lowercase();
    if slug.is_empty() {
        format!("cat{}", value.len())
    } else {
        slug
    }
}

fn settings_file_name() -> &'static str {
    if cfg!(debug_assertions) {
        "settings.dev.json"
    } else {
        "settings.json"
    }
}

pub fn path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|err| format!("no encuentro la carpeta de configuración: {err}"))?;
    std::fs::create_dir_all(&dir)
        .map_err(|err| format!("no pude crear «{}»: {err}", dir.display()))?;
    Ok(dir.join(settings_file_name()))
}

/// Carpeta de la app anterior al renombrado (`mi-reproductor`). Existe solo para
/// no perder los ajustes de quien ya tenía configurada la versión vieja.
const LEGACY_DIR: &str = "com.mireproductor.app";

/// Si todavía no hay ajustes con el identificador nuevo, hereda los del antiguo.
fn inherit_legacy_settings(app: &AppHandle, file: &std::path::Path) {
    // El clon en modo desarrollo arranca con los valores de fábrica.
    if cfg!(debug_assertions) || file.exists() {
        return;
    }
    let Ok(dir) = app.path().app_config_dir() else {
        return;
    };
    let Some(root) = dir.parent() else {
        return;
    };
    let legacy = root.join(LEGACY_DIR).join("settings.json");
    if legacy.exists() {
        let _ = std::fs::copy(&legacy, file);
    }
}

/// Carga los ajustes. Un JSON corrupto no rompe el arranque: se aparta y se
/// empieza con los valores por defecto.
pub fn load(app: &AppHandle) -> Settings {
    let Ok(file) = path(app) else {
        return Settings::default();
    };
    inherit_legacy_settings(app, &file);
    let Ok(text) = std::fs::read_to_string(&file) else {
        return Settings::default();
    };
    match serde_json::from_str::<Settings>(&text) {
        Ok(settings) => {
            let mut settings = migrate(settings);
            settings.sanitize();
            settings
        }
        Err(_) => {
            let _ = std::fs::rename(&file, file.with_extension("json.invalid"));
            Settings::default()
        }
    }
}

/// Ajusta los valores por defecto que han cambiado entre versiones.
fn migrate(mut settings: Settings) -> Settings {
    if settings.version < 2 {
        // En v1 el passthrough S/PDIF venía activo; con equipos que no aceptan
        // bitstream dejaba el vídeo en 0:00, así que pasa a ser opt-in.
        settings.player.passthrough = false;
    }
    if settings.version < 3 {
        // En v2 el passthrough era un booleano aparte. Si el usuario lo tenía
        // activo se conserva como modo de altavoces; si no, arranca en `auto`.
        if settings.player.passthrough {
            settings.player.speaker_layout = SPEAKER_PASSTHROUGH.to_string();
        }
    }
    settings.version = SETTINGS_VERSION;
    settings
}

pub fn save(app: &AppHandle, mut settings: Settings) -> Result<Settings, String> {
    settings.sanitize();
    let file = path(app)?;
    let text = serde_json::to_string_pretty(&settings)
        .map_err(|err| format!("no pude serializar los ajustes: {err}"))?;
    let tmp = file.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|err| format!("no pude escribir los ajustes: {err}"))?;
    std::fs::rename(&tmp, &file).map_err(|err| format!("no pude guardar los ajustes: {err}"))?;
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn una_url_de_manifest_se_queda_en_la_base_del_addon() {
        assert_eq!(
            normalize_stremio_base("https://addon.example/secret/manifest.json"),
            "https://addon.example/secret"
        );
        assert_eq!(
            normalize_stremio_base("https://addon.example/secret/manifest.json?extra=1"),
            "https://addon.example/secret"
        );
        assert_eq!(normalize_stremio_base("  https://addon.example/base/  "), "https://addon.example/base");
    }

    #[test]
    fn los_addons_vacios_o_repetidos_no_se_guardan() {
        let mut settings = Settings::default();
        settings.services.zilean_url = "nota-una-url".into();
        settings.services.extra_stremio_addons = vec![
            ExtraAddon {
                name: " Comet ".into(),
                url: "https://comet.example/config/manifest.json".into(),
                enabled: true,
            },
            ExtraAddon {
                name: "otra vez".into(),
                url: "https://comet.example/config/".into(),
                enabled: false,
            },
            ExtraAddon { name: String::new(), url: "ftp://no".into(), enabled: true },
        ];
        settings.sanitize();
        assert!(settings.services.zilean_url.is_empty());
        // El de fábrica (PeLis) se recupera; el Comet propio se conserva limpio
        // y el repetido o inválido se descarta.
        let comet = settings
            .services
            .extra_stremio_addons
            .iter()
            .find(|addon| addon.url == "https://comet.example/config")
            .expect("Comet propio");
        assert_eq!(comet.name, "Comet");
        assert!(comet.enabled);
        assert_eq!(
            settings
                .services
                .extra_stremio_addons
                .iter()
                .filter(|addon| addon.url.contains("comet.example"))
                .count(),
            1
        );
    }

    #[test]
    fn un_pc_recien_instalado_ya_busca_en_pelis() {
        let settings = Settings::default();
        let urls: Vec<&str> = settings
            .services
            .extra_stremio_addons
            .iter()
            .map(|addon| addon.url.as_str())
            .collect();
        assert!(urls.contains(&FACTORY_PELIS_ADDON), "PeLis falta en los ajustes iniciales");
        assert!(settings.services.extra_stremio_addons.iter().all(|addon| addon.enabled));
    }

    /// El caso real: un `settings.json` guardado sin PeLis (o guardado por un
    /// webview con su propia lista) debe recuperarlo al sanear.
    #[test]
    fn los_addons_de_fabrica_se_recuperan_en_cada_guardado() {
        let mut settings: Settings = serde_json::from_str(
            r#"{ "version": 4, "services": { "extraStremioAddons": [
                { "name": "Mio", "url": "https://mi.addon/token", "enabled": true }
            ] } }"#,
        )
        .unwrap();
        assert_eq!(settings.services.extra_stremio_addons.len(), 1);
        settings.sanitize();
        let urls: Vec<&str> = settings
            .services
            .extra_stremio_addons
            .iter()
            .map(|addon| addon.url.as_str())
            .collect();
        assert!(urls.contains(&FACTORY_PELIS_ADDON));
        assert!(urls.contains(&"https://mi.addon/token"));

        // Idempotente: guardar otra vez no lo duplica.
        settings.sanitize();
        let pelis = settings
            .services
            .extra_stremio_addons
            .iter()
            .filter(|addon| addon.url == FACTORY_PELIS_ADDON)
            .count();
        assert_eq!(pelis, 1);
    }

    /// Añadir PeLis a mano en Ajustes deja el nombre en blanco; el guardado
    /// debe ponerle nombre para que se reconozca en la lista.
    #[test]
    fn un_pelis_sin_nombre_se_llama_pelis() {
        let mut settings = Settings::default();
        settings.services.extra_stremio_addons = vec![ExtraAddon {
            name: "  ".into(),
            url: format!("{FACTORY_PELIS_ADDON}/"),
            enabled: true,
        }];
        settings.sanitize();
        let pelis: Vec<&ExtraAddon> = settings
            .services
            .extra_stremio_addons
            .iter()
            .filter(|addon| addon.url == FACTORY_PELIS_ADDON)
            .collect();
        assert_eq!(pelis.len(), 1, "PeLis no debe duplicarse");
        assert_eq!(pelis[0].name, "PeLis");
    }

    #[test]
    fn los_ajustes_por_defecto_arrancan_con_bienvenida() {
        let settings = Settings::default();
        assert!(settings.first_run);
        // El passthrough S/PDIF es opt-in: con él por defecto, las pistas DTS
        // dejaban el vídeo clavado en 0:00 en equipos sin bitstream.
        assert!(!settings.player.passthrough);
        assert_eq!(settings.player.speaker_layout, SPEAKER_AUTO);
        assert_eq!(settings.player.eq_preset, EQ_STANDARD);
        assert_eq!(settings.player.cache_mib, 512);
        assert_eq!(settings.version, SETTINGS_VERSION);
    }

    #[test]
    fn un_settings_v1_deja_el_passthrough_desactivado() {
        let legacy: Settings = serde_json::from_str(
            r#"{ "version": 1, "player": { "passthrough": true, "cacheMib": 512 } }"#,
        )
        .unwrap();
        let migrated = migrate(legacy);
        assert!(!migrated.player.passthrough);
        assert_eq!(migrated.player.speaker_layout, SPEAKER_AUTO);
        assert_eq!(migrated.version, SETTINGS_VERSION);

        // Un ajuste v2 con passthrough activo conserva el bitstream como modo
        // de altavoces al migrar a v3.
        let current: Settings = serde_json::from_str(
            r#"{ "version": 2, "player": { "passthrough": true } }"#,
        )
        .unwrap();
        let migrated = migrate(current);
        assert!(migrated.player.passthrough);
        assert_eq!(migrated.player.speaker_layout, SPEAKER_PASSTHROUGH);

        // Un v2 sin passthrough arranca en automático.
        let plain: Settings =
            serde_json::from_str(r#"{ "version": 2, "player": { "passthrough": false } }"#)
                .unwrap();
        assert_eq!(migrate(plain).player.speaker_layout, SPEAKER_AUTO);
    }

    #[test]
    fn sanitize_normaliza_altavoces_y_ecualizacion() {
        let mut settings = Settings::default();
        settings.player.speaker_layout = " 5.1 ".into();
        settings.player.eq_preset = " CINEMA ".into();
        settings.sanitize();
        assert_eq!(settings.player.speaker_layout, "5.1");
        assert_eq!(settings.player.eq_preset, "cinema");
        assert_eq!(settings.player.audio_exclusive, "auto");
        assert!(!settings.player.passthrough);

        // Valores desconocidos vuelven al defecto y el alias se deriva del modo.
        settings.player.speaker_layout = "dolby-atmos-64".into();
        settings.player.eq_preset = "metal".into();
        settings.player.audio_exclusive = "exclusive".into();
        settings.sanitize();
        assert_eq!(settings.player.speaker_layout, SPEAKER_AUTO);
        assert_eq!(settings.player.eq_preset, EQ_STANDARD);
        assert_eq!(settings.player.audio_exclusive, AUDIO_EXCLUSIVE_AUTO);

        settings.player.speaker_layout = "passthrough".into();
        settings.sanitize();
        assert!(settings.player.passthrough);
    }

    #[test]
    fn normaliza_el_prefijo_del_id_de_dispositivo_de_audio() {
        let mut settings = Settings::default();
        settings.player.audio_device =
            "{0.0.0.00000000}.{7924efa1-f763-4925-9b7c-46443fb3e9e8}".into();
        settings.sanitize();
        assert_eq!(
            settings.player.audio_device,
            "{7924efa1-f763-4925-9b7c-46443fb3e9e8}"
        );

        // Sin prefijo se conserva tal cual.
        settings.player.audio_device = "{7924efa1-f763-4925-9b7c-46443fb3e9e8}".into();
        settings.sanitize();
        assert_eq!(
            settings.player.audio_device,
            "{7924efa1-f763-4925-9b7c-46443fb3e9e8}"
        );

        // Vacío (por defecto del sistema) no se toca.
        settings.player.audio_device = "  ".into();
        settings.sanitize();
        assert_eq!(settings.player.audio_device, "");
    }

    #[test]
    fn sanitize_sube_la_version_para_no_remigrar() {
        let mut settings = Settings::default();
        settings.version = 0;
        settings.sanitize();
        assert_eq!(settings.version, SETTINGS_VERSION);
    }

    #[test]
    fn un_json_parcial_hereda_los_valores_por_defecto() {
        let settings: Settings = serde_json::from_str(r#"{ "firstRun": false }"#).unwrap();
        assert!(!settings.first_run);
        assert!(settings.services.alldebrid.enabled);
        assert_eq!(settings.player.cache_mib, 512);
    }

    #[test]
    fn sanitize_acota_cache_y_descarta_catalogos_invalidos_o_repetidos() {        let mut settings = Settings::default();
        settings.player.cache_mib = 99_999;
        settings.player.audio_lang = "  , ,".into();
        settings.catalogs = vec![
            CatalogProfile {
                id: String::new(),
                url: " https://host/mi-catalogo.json ".into(),
                label: "".into(),
                enabled: true,
            },
            CatalogProfile {
                id: "dup".into(),
                url: "https://host/mi-catalogo.json".into(),
                label: "".into(),
                enabled: false,
            },
            CatalogProfile {
                id: "vacio".into(),
                url: "   ".into(),
                label: "".into(),
                enabled: true,
            },
        ];
        settings.sanitize();

        assert_eq!(settings.player.cache_mib, CACHE_MAX_MIB);
        assert_eq!(settings.player.audio_lang, DEFAULT_AUDIO_LANG);
        assert_eq!(settings.catalogs.len(), 1);
        assert_eq!(settings.catalogs[0].id, "micatalogojson");
        assert_eq!(settings.catalogs[0].url, "https://host/mi-catalogo.json");
    }

    #[test]
    fn el_proveedor_activo_desconocido_vuelve_a_alldebrid() {
        let mut settings = Settings::default();
        settings.services.debrid.active = "Premiumize".into();
        settings.sanitize();
        assert_eq!(settings.services.debrid.active, "alldebrid");

        settings.services.debrid.active = " TorBox ".into();
        settings.sanitize();
        assert_eq!(settings.services.debrid.active, "torbox");
    }

    #[test]
    fn los_ajustes_antiguos_sin_debrid_heredan_los_nuevos_campos() {
        let settings: Settings = serde_json::from_str(
            r#"{ "services": { "alldebrid": { "enabled": false } } }"#,
        )
        .unwrap();
        assert!(!settings.services.alldebrid.enabled);
        assert!(settings.services.realdebrid.enabled);
        assert!(settings.services.torbox.enabled);
        assert_eq!(settings.services.debrid.active, "alldebrid");
    }

    #[test]
    fn detecta_los_catalogos_que_desaparecen() {
        let profile = |id: &str| CatalogProfile {
            id: id.into(),
            url: format!("https://host/{id}.json"),
            label: String::new(),
            enabled: true,
        };
        let old = vec![profile("uno"), profile("dos"), profile("tres")];
        let new = vec![profile("dos")];
        let mut removed = removed_catalog_ids(&old, &new);
        removed.sort();
        assert_eq!(removed, vec!["tres".to_string(), "uno".to_string()]);
        assert!(removed_catalog_ids(&new, &old).is_empty());
    }
}

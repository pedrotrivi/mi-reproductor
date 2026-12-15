#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio_devices;
mod catalog;
mod catalog_importer;
mod debrid;
mod discover;
mod env_config;
mod library;
mod nebula;
mod mpv_controller;
mod private_catalog;
mod probe;
mod release;
mod secrets;
mod settings;
mod stream_proxy;
mod tmdb;
mod trakt;

use debrid::Provider;
use serde::Serialize;
use std::sync::Mutex;
use stream_proxy::StreamProxy;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_libmpv::MpvExt;

struct AppState {
    app: AppHandle,
    proxy: Mutex<Option<StreamProxy>>,
    /// Solo tiene valores en builds de desarrollo (ver `env_config::load`).
    env: env_config::EnvFile,
    settings: Mutex<settings::Settings>,
}

impl AppState {
    /// Secreto de este usuario de Windows. El `.env` solo existe en desarrollo:
    /// el instalable y el portable lo reciben vacío y no llevan claves dentro.
    fn secret(&self, id: &str) -> Option<String> {
        secrets::get(id).or_else(|| {
            if let Some(provider) = Provider::from_id(id) {
                return provider
                    .env_keys()
                    .iter()
                    .find_map(|key| self.env.get(key))
                    .map(str::to_string);
            }
            match id {
                secrets::TMDB => self
                    .env
                    .get("VITE_TMDB_API_KEY")
                    .or_else(|| self.env.get("TMDB_API_KEY"))
                    .map(str::to_string),
                _ => None,
            }
        })
    }

    fn services(&self) -> settings::Services {
        self.settings
            .lock()
            .map(|slot| slot.services.clone())
            .unwrap_or_default()
    }

    fn provider_enabled(&self, provider: Provider) -> bool {
        let services = self.services();
        match provider {
            Provider::AllDebrid => services.alldebrid.enabled,
            Provider::RealDebrid => services.realdebrid.enabled,
            Provider::TorBox => services.torbox.enabled,
        }
    }

    /// Aplica un cambio a los ajustes, los persiste y devuelve la versión ya
    /// normalizada. El candado se suelta antes de escribir en disco.
    fn update_settings<F>(&self, edit: F) -> Result<settings::Settings, String>
    where
        F: FnOnce(&mut settings::Settings),
    {
        let mut next = {
            let slot = self.settings.lock().map_err(|err| err.to_string())?;
            slot.clone()
        };
        edit(&mut next);
        let saved = settings::save(&self.app, next)?;
        if let Ok(mut slot) = self.settings.lock() {
            *slot = saved.clone();
        }
        Ok(saved)
    }

    /// Proveedor que resuelve magnets ahora mismo.
    ///
    /// Se respeta el elegido en Ajustes si tiene clave y está activo; si no, se
    /// usa el primero conectado para que un ajuste heredado no deje la app muda.
    fn active_debrid(&self) -> Result<(Provider, String), String> {
        let services = self.services();
        let active = Provider::from_id(&services.debrid.active).unwrap_or(Provider::AllDebrid);

        if self.provider_enabled(active) {
            if let Some(key) = self.secret(active.id()) {
                return Ok((active, key));
            }
        }
        for provider in Provider::ALL {
            if provider != active && self.provider_enabled(provider) {
                if let Some(key) = self.secret(provider.id()) {
                    return Ok((provider, key));
                }
            }
        }

        Err("Conecta AllDebrid, Real-Debrid o TorBox en Ajustes → Servicios".into())
    }

    /// Proveedores con clave, empezando por el elegido en Ajustes.
    ///
    /// Los enlaces de hoster se prueban en cadena: si uno no soporta el hoster
    /// (o falla), se intenta con el siguiente conectado.
    fn debrid_candidates(&self) -> Vec<(Provider, String)> {
        let services = self.services();
        let chosen = Provider::from_id(&services.debrid.active).unwrap_or(Provider::AllDebrid);
        let mut order = vec![chosen];
        order.extend(Provider::ALL.into_iter().filter(|provider| *provider != chosen));
        order
            .into_iter()
            .filter(|provider| self.provider_enabled(*provider))
            .filter_map(|provider| self.secret(provider.id()).map(|key| (provider, key)))
            .collect()
    }

    /// 1fichier (catálogo Nebula) se desbloquea en AllDebrid. Si TorBox va
    /// primero puede quedarse el enlace y el reproductor se cierra al fallar.
    fn debrid_candidates_for(&self, link: &str) -> Vec<(Provider, String)> {
        let mut candidates = self.debrid_candidates();
        let host = debrid::classify(link).1.unwrap_or_default();
        if host.eq_ignore_ascii_case("1fichier") {
            candidates.sort_by_key(|(provider, _)| match provider {
                Provider::AllDebrid => 0,
                _ => 1,
            });
        }
        candidates
    }

    /// Desbloquea un enlace de hoster con el primer proveedor que pueda.
    ///
    /// Un desbloqueo correcto no garantiza que el enlace sirva: el CDN del
    /// proveedor puede devolver una página de error o no contestar (AllDebrid
    /// con MediaFire en MP4, por ejemplo). Se sondea el enlace y, si no entrega
    /// vídeo, se prueba el siguiente proveedor conectado.
    async fn unlock_verified(&self, link: &str) -> UnlockReport {
        let candidates = self.debrid_candidates_for(link);
        let mut report = UnlockReport::default();
        let mut soft: Option<(Provider, debrid::UnlockedLink)> = None;
        for (provider, key) in candidates {
            match debrid::unlock_hoster_link(provider, &key, link).await {
                Ok(unlocked) => match probe_stream(&unlocked.url).await {
                    Ok(()) => {
                        report.provider = Some(provider);
                        report.unlocked = Some(unlocked);
                        return report;
                    }
                    Err(ProbeFailure::Timeout) => {
                        // Puede ser un CDN lento: si ningún proveedor entrega
                        // mejor, se intenta reproducir este.
                        report
                            .failures
                            .push(format!("{}: el enlace no respondió", provider.label()));
                        soft.get_or_insert((provider, unlocked));
                    }
                    Err(ProbeFailure::Broken(note)) => {
                        report
                            .failures
                            .push(format!("{}: {}", provider.label(), note));
                    }
                },
                Err(err) if err.unsupported() => {
                    report
                        .unsupported
                        .push(format!("{}: {}", provider.label(), err.message));
                }
                Err(err) => report.failures.push(format!("{}: {}", provider.label(), err)),
            }
        }
        if let Some((provider, unlocked)) = soft {
            report.provider = Some(provider);
            report.unlocked = Some(unlocked);
        }
        report
    }

    /// Desbloquea o explica por qué no se puede reproducir.
    async fn unlock_link(&self, link: &str) -> Result<debrid::UnlockedLink, String> {
        if self.debrid_candidates().is_empty() {
            return Err("Conecta AllDebrid, Real-Debrid o TorBox en Ajustes → Servicios".into());
        }
        let report = self.unlock_verified(link).await;
        match report.unlocked {
            Some(unlocked) => Ok(unlocked),
            None if !report.failures.is_empty() => Err(report.failures.join(" · ")),
            None => Err(format!(
                "ningún proveedor soporta ese hoster ({})",
                report.unsupported.join(" · ")
            )),
        }
    }

    /// Perfil de catálogo guardado en Ajustes. El webview solo manda su id.
    fn catalog_profile(&self, id: &str) -> Result<settings::CatalogProfile, String> {
        let id = id.trim();
        if id.is_empty() {
            return Err("indica el catálogo".into());
        }
        self.settings
            .lock()
            .map_err(|err| err.to_string())?
            .catalogs
            .iter()
            .find(|profile| profile.id == id)
            .cloned()
            .ok_or_else(|| format!("no encuentro el catálogo «{id}»: vuelve a añadirlo en Ajustes"))
    }

    /// Credenciales de un catálogo privado. El `.env` solo cuenta en desarrollo
    /// y únicamente como atajo para probar sin escribir las claves en Ajustes.
    fn catalog_credentials(&self, profile_id: &str) -> catalog::Credentials {
        let apikey = secrets::get(&secrets::catalog_apikey_id(profile_id))
            .or_else(|| self.env.get("SUPABASE_ANON_KEY").map(str::to_string))
            .or_else(|| self.env.get("SUPABASE_CATALOG_KEY").map(str::to_string));
        let token = secrets::get(&secrets::catalog_token_id(profile_id))
            .or_else(|| self.env.get("SUPABASE_CATALOG_TOKEN").map(str::to_string));
        catalog::Credentials { apikey, token }
    }

    fn catalog_auth(&self, profile_id: &str) -> CatalogAuth {
        let credentials = self.catalog_credentials(profile_id);
        let apikey_id = secrets::catalog_apikey_id(profile_id);
        let token_id = secrets::catalog_token_id(profile_id);
        CatalogAuth {
            apikey: make_status(
                &apikey_id,
                secrets::get(&apikey_id).is_some(),
                credentials.apikey.is_some(),
            ),
            token: make_status(
                &token_id,
                secrets::get(&token_id).is_some(),
                credentials.token.is_some(),
            ),
        }
    }
}

/// Resultado de desbloquear un enlace probando los proveedores en cadena.
#[derive(Default)]
struct UnlockReport {
    provider: Option<Provider>,
    unlocked: Option<debrid::UnlockedLink>,
    /// Hoster que el proveedor no soporta.
    unsupported: Vec<String>,
    /// Desbloqueo o sondeo que falló.
    failures: Vec<String>,
}

enum ProbeFailure {
    /// El CDN no contestó a tiempo: puede ser lentitud puntual.
    Timeout,
    /// El CDN contestó con un error o con una página web.
    Broken(String),
}

/// Pide los primeros 64 bytes del enlace directo para confirmar que sirve
/// vídeo. Evita mandar a mpv una página de error (y permite probar el
/// siguiente proveedor) sin descargar nada apreciable.
async fn probe_stream(url: &str) -> Result<(), ProbeFailure> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(6))
        .connect_timeout(std::time::Duration::from_secs(4))
        .build()
        .map_err(|err| ProbeFailure::Broken(err.to_string()))?;
    let response = client
        .get(url)
        .header(reqwest::header::RANGE, "bytes=0-63")
        .header(reqwest::header::USER_AGENT, "Nebula/0.1")
        .send()
        .await
        .map_err(|err| {
            if err.is_timeout() {
                ProbeFailure::Timeout
            } else {
                ProbeFailure::Broken(err.to_string())
            }
        })?;
    if !response.status().is_success() {
        return Err(ProbeFailure::Broken(format!(
            "el CDN devolvió HTTP {}",
            response.status().as_u16()
        )));
    }
    let body = response
        .bytes()
        .await
        .map_err(|err| ProbeFailure::Broken(err.to_string()))?;
    if body.first() == Some(&b'<') {
        return Err(ProbeFailure::Broken(
            "el hoster devolvió una página de error en vez del fichero".into(),
        ));
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SecretStatus {
    id: String,
    configured: bool,
    /// `keyring` (guardado en este PC), `env` (solo desarrollo) o `null`.
    source: Option<&'static str>,
    masked: Option<String>,
}

fn status_of(state: &AppState, id: &str) -> SecretStatus {
    make_status(id, secrets::get(id).is_some(), state.secret(id).is_some())
}

/// Estado de un secreto sin revelarlo: solo si existe, de dónde sale y la máscara.
fn make_status(id: &str, stored: bool, fallback: bool) -> SecretStatus {
    let source = if stored {
        Some("keyring")
    } else if fallback {
        Some("env")
    } else {
        None
    };
    let masked = secrets::masked(id).or_else(|| (source == Some("env")).then(|| "••••".to_string()));
    SecretStatus {
        id: id.to_string(),
        configured: source.is_some(),
        source,
        masked,
    }
}

/// Credenciales de un catálogo privado (`apikey` + `Bearer`), solo enmascaradas.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CatalogAuth {
    apikey: SecretStatus,
    token: SecretStatus,
}

// ---------------------------------------------------------------------------
// Ajustes y secretos
// ---------------------------------------------------------------------------

#[tauri::command]
fn settings_get(state: State<'_, AppState>) -> settings::Settings {
    state
        .settings
        .lock()
        .map(|slot| slot.clone())
        .unwrap_or_default()
}

#[tauri::command]
fn settings_save(
    next: settings::Settings,
    state: State<'_, AppState>,
) -> Result<settings::Settings, String> {
    let previous = state
        .settings
        .lock()
        .map(|slot| slot.catalogs.clone())
        .unwrap_or_default();
    let saved = settings::save(&state.app, next)?;

    // Un catálogo borrado no debe dejar sus claves en el Credential Manager.
    for id in settings::removed_catalog_ids(&previous, &saved.catalogs) {
        let _ = secrets::clear(&secrets::catalog_apikey_id(&id));
        let _ = secrets::clear(&secrets::catalog_token_id(&id));
    }

    if let Ok(mut slot) = state.settings.lock() {
        *slot = saved.clone();
    }
    Ok(saved)
}

#[tauri::command]
fn settings_reset(state: State<'_, AppState>) -> Result<settings::Settings, String> {
    let saved = settings::save(&state.app, settings::Settings::default())?;
    if let Ok(mut slot) = state.settings.lock() {
        *slot = saved.clone();
    }
    Ok(saved)
}

/// Ruta del settings.json, para enseñarla en Ajustes → Acerca de.
#[tauri::command]
fn settings_path(state: State<'_, AppState>) -> Option<String> {
    settings::path(&state.app)
        .ok()
        .map(|path| path.display().to_string())
}

#[tauri::command]
fn secret_status(id: String, state: State<'_, AppState>) -> SecretStatus {
    status_of(&state, &id)
}

#[tauri::command]
fn secret_set(
    id: String,
    value: String,
    state: State<'_, AppState>,
) -> Result<SecretStatus, String> {
    secrets::set(&id, &value)?;
    Ok(status_of(&state, &id))
}

#[tauri::command]
fn secret_clear(id: String, state: State<'_, AppState>) -> Result<SecretStatus, String> {
    secrets::clear(&id)?;
    Ok(status_of(&state, &id))
}

/// Prueba real contra el proveedor: cuenta, plan y caducidad.
#[tauri::command]
async fn service_test(id: String, state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    if id == secrets::NEWZNAB {
        let key = state
            .secret(secrets::NEWZNAB)
            .ok_or_else(|| "Newznab no está conectado: guarda la API key".to_string())?;
        let url = state.services().newznab_url;
        return discover::probe_newznab(&url, &key).await;
    }

    if id == secrets::TMDB {
        let key = state
            .secret(secrets::TMDB)
            .ok_or_else(|| "TMDB no está conectado: guarda tu API key".to_string())?;
        return tmdb::check(&key).await;
    }

    let provider = Provider::from_id(&id).ok_or_else(|| format!("servicio desconocido: {id}"))?;
    let key = state.secret(provider.id()).ok_or_else(|| {
        format!(
            "{} no está conectado: guarda su API key en Ajustes → Servicios",
            provider.label()
        )
    })?;

    let account = debrid::account(provider, &key).await?;
    Ok(serde_json::json!({
        "ok": true,
        "account": account.username,
        "email": account.email,
        "plan": account.plan,
        "premium": account.premium,
        "expires": account.expires_at,
        "detail": format!("{} responde correctamente", provider.label()),
    }))
}

#[tauri::command]
async fn tmdb_request(
    path: String,
    params: Option<std::collections::HashMap<String, String>>,
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    let key = state.secret(secrets::TMDB).ok_or_else(|| {
        "TMDB no está configurado: añade tu API key en Ajustes → Servicios".to_string()
    })?;
    let params: Vec<(String, String)> = params.unwrap_or_default().into_iter().collect();
    tmdb::request(&path, &params, &key).await
}

// ---------------------------------------------------------------------------
// Reproducción
// ---------------------------------------------------------------------------

fn is_remote(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

fn is_magnet(url: &str) -> bool {
    url.to_ascii_lowercase().starts_with("magnet:")
}

/// Decodifica `%XX` sin dependencias (los enlaces de Debrid suelen ir en claro).
fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = &value[index + 1..index + 3];
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                out.push(byte);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Nombre legible a partir de una URL (magnet: `dn=`, http(s): último segmento).
fn display_name_from(url: &str) -> Option<String> {
    if is_magnet(url) {
        let after = url.split_once("dn=")?.1;
        let name = after.split(['&', '#']).next()?;
        let name = percent_decode(&name.replace('+', " "));
        return (!name.trim().is_empty()).then(|| name.trim().to_string());
    }
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let last = path.rsplit('/').next()?.trim();
    if last.is_empty() || !last.contains('.') {
        return None;
    }
    Some(percent_decode(last))
}

/// Carga una URL ya resuelta: remota pasa por el proxy, local va directa a mpv.
fn play_url(url: &str, title: Option<&str>, state: &AppState) -> Result<(), String> {
    if stream_proxy::is_lazy_playback(url) {
        let _ = state.app.emit("player://status", "Abriendo el enlace del proveedor…");
    }
    let resolved = stream_proxy::resolve_lazy_url(url)?;
    let url = resolved.as_str();
    let mut replacement = None;
    let target = if is_remote(url) {
        let proxy = StreamProxy::start(url.to_string(), 64 * 1024 * 1024)?;
        let local = proxy.local_url();
        // Un CDN que no responde deja mpv en 0:00 sin decir nada: el hilo
        // vigila el primer fallo del proxy y lo publica como estado.
        let errors = proxy.error_slot();
        let app = state.app.clone();
        std::thread::spawn(move || {
            // Vigila durante 5 minutos: los cortes también llegan a mitad de
            // reproducción, no solo al arrancar.
            for _ in 0..600 {
                std::thread::sleep(std::time::Duration::from_millis(500));
                let found = errors.lock().ok().and_then(|slot| slot.clone());
                if let Some(err) = found {
                    let _ = app.emit(
                        "player://error",
                        format!("El servidor del vídeo no responde: {err}"),
                    );
                    return;
                }
            }
        });
        replacement = Some(proxy);
        local
    } else {
        url.to_string()
    };
    let fallback = display_name_from(url);
    mpv_controller::load_file(&state.app, &target, title.or(fallback.as_deref()))?;
    *state.proxy.lock().map_err(|err| err.to_string())? = replacement;
    Ok(())
}

/// Carga una URL. Si es la página de un hoster (1fichier, Rapidgator,
/// AllDebrid…) la desbloquea antes con el proveedor Debrid activo para pasar
/// al proxy Range un enlace directo de CDN.
///
/// Si el desbloqueo falla se devuelve el error: una página de hoster es HTML y
/// mandarla a libmpv deja el reproductor en 0:00 sin pista de lo que pasa.
/// Las URLs que no necesitan desbloqueo (HLS público, archivo local…) se
/// reproducen tal cual.
#[tauri::command]
async fn player_load(
    url: String,
    title: Option<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let url = url.trim().to_string();
    if url.is_empty() {
        return Err("indica un archivo o una URL".into());
    }
    if is_magnet(&url) {
        return Err("los enlaces magnet se abren con player_load_magnet".into());
    }

    if debrid::needs_unlock(&url) {
        let _ = state
            .app
            .emit("player://status", "Desbloqueando el enlace del hoster…");
        match state.unlock_link(&url).await {
            Ok(unlocked) => {
                let visible = title
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| unlocked.filename.clone());
                return play_url(&unlocked.url, Some(&visible), &state);
            }
            Err(note) => {
                let _ = state.app.emit(
                    "player://status",
                    format!("No pude desbloquear el enlace: {note}"),
                );
                return Err(format!(
                    "No pude desbloquear el enlace del hoster: {note}"
                ));
            }
        }
    }

    play_url(&url, title.as_deref(), &state)
}

/// Detiene libmpv y suelta el proxy: al volver del reproductor al catálogo.
#[tauri::command]
fn player_stop(state: State<'_, AppState>) -> Result<(), String> {
    mpv_controller::stop(&state.app)?;
    *state.proxy.lock().map_err(|err| err.to_string())? = None;
    Ok(())
}

/// Devuelve el JSON de un catálogo remoto o de un archivo local.
/// Carga el JSON de un catálogo.
///
/// Con `profile_id`, el backend usa la URL del perfil y sus credenciales del
/// Credential Manager: el webview nunca ve la `apikey` ni el token. Sin perfil
/// solo sirve para catálogos públicos o rutas locales.
#[tauri::command]
async fn catalog_load(
    source: Option<String>,
    profile_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let (url, credentials) = match profile_id.as_deref().map(str::trim).filter(|id| !id.is_empty()) {
        Some(id) => {
            let profile = state.catalog_profile(id)?;
            let credentials = state.catalog_credentials(&profile.id);
            (profile.url, credentials)
        }
        None => (
            source.unwrap_or_default().trim().to_string(),
            catalog::Credentials::default(),
        ),
    };

    if url.is_empty() {
        return Err("el catálogo no tiene URL: añádela en Ajustes → Catálogo".into());
    }
    let cache = state
        .app
        .path()
        .app_data_dir()
        .ok()
        .map(|dir| dir.join("catalog_cache"));
    if credentials.is_public() {
        return catalog::load(&url, cache.as_deref()).await;
    }
    catalog::load_with(&url, &credentials, cache.as_deref()).await
}

fn trakt_credentials(state: &AppState) -> Option<(String, String)> {
    let settings = state.settings.lock().ok()?;
    let prefs = &settings.services.trakt;
    if !prefs.enabled {
        return None;
    }
    let client_id = prefs.client_id.trim();
    if client_id.is_empty() {
        return None;
    }
    let token = state.secret(trakt::TOKEN)?;
    let token = token.trim();
    if token.is_empty() {
        return None;
    }
    Some((client_id.to_string(), token.to_string()))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NebulaRefreshResponse {
    message: String,
    updated: bool,
    movies: u32,
    series: u32,
    links: u32,
}

/// Descarga/actualiza el catálogo NBX y devuelve el JSON exportado para el frontend.
#[tauri::command]
async fn nebula_refresh_catalog(
    app: AppHandle,
    state: State<'_, AppState>,
    export_only: Option<bool>,
) -> Result<NebulaRefreshResponse, String> {
    let sync_path = {
        let settings = state
            .settings
            .lock()
            .map_err(|_| "ajustes bloqueados".to_string())?;
        settings.nebula.sync_json_path.trim().to_string()
    };
    if sync_path.is_empty() {
        return Err("indica la ruta a sync.json en Ajustes → Catálogo → Nebula".into());
    }
    let result = nebula::sync::refresh_catalog(&app, &sync_path, export_only.unwrap_or(false)).await?;
    Ok(NebulaRefreshResponse {
        message: result
            .message
            .unwrap_or_else(|| "Catálogo Nebula listo".to_string()),
        updated: result.updated.unwrap_or(false),
        movies: result.movies.unwrap_or(0),
        series: result.series.unwrap_or(0),
        links: result.links.unwrap_or(0),
    })
}

/// Fuentes Nebula de un título (consulta la SQLite local, sin cargar el catálogo entero).
#[tauri::command]
async fn nebula_title_sources(
    app: AppHandle,
    state: State<'_, AppState>,
    tmdb_id: i64,
) -> Result<String, String> {
    let sync_path = {
        let settings = state
            .settings
            .lock()
            .map_err(|_| "ajustes bloqueados".to_string())?;
        if !settings.nebula.enabled {
            return Ok(r#"{"version":1,"entries":[]}"#.to_string());
        }
        settings.nebula.sync_json_path.trim().to_string()
    };
    nebula::sync::title_sources(&app, &sync_path, tmdb_id).await
}

/// Convierte `nebula://<id>` en URL de hoster vía API pública del servidor Nebula.
#[tauri::command]
async fn nebula_resolve_uri(
    state: State<'_, AppState>,
    uri: String,
) -> Result<nebula::ResolveResult, String> {
    let (sync_path, resolver_override) = {
        let settings = state
            .settings
            .lock()
            .map_err(|_| "ajustes bloqueados".to_string())?;
        (
            settings.nebula.sync_json_path.trim().to_string(),
            settings.nebula.resolver_url.clone(),
        )
    };
    if sync_path.is_empty() {
        return Err("configura sync.json en Ajustes → Catálogo → Nebula".into());
    }
    nebula::resolve_nebula_uri(&uri, &sync_path, &resolver_override).await
}

/// «Seguir viendo» de Trakt. Lista vacía si la cuenta no está conectada.
#[tauri::command]
async fn trakt_playback(state: State<'_, AppState>) -> Result<Vec<trakt::PlaybackRow>, String> {
    let Some((client_id, token)) = trakt_credentials(&state) else {
        return Ok(Vec::new());
    };
    trakt::playback(&client_id, &token).await
}

/// Scrobble (`start`, `pause` o `stop`). Sin cuenta, no hace nada.
#[tauri::command]
async fn trakt_scrobble(item: trakt::ScrobbleInput, state: State<'_, AppState>) -> Result<(), String> {
    let Some((client_id, token)) = trakt_credentials(&state) else {
        return Ok(());
    };
    trakt::scrobble(&client_id, &token, &item).await
}

/// Biblioteca del usuario (importaciones, seguir viendo, mi lista) en disco.
///
/// El webview guarda además una copia en `localStorage` para pintar al instante;
/// el fichero es la fuente de verdad y lo comparten dev y la app compilada.
#[tauri::command]
fn library_load(key: String, state: State<'_, AppState>) -> Result<Option<String>, String> {
    library::load(&state.app, &key)
}

#[tauri::command]
fn library_save(key: String, json: String, state: State<'_, AppState>) -> Result<(), String> {
    library::save(&state.app, &key, &json)
}

#[tauri::command]
fn catalog_auth_status(profile_id: String, state: State<'_, AppState>) -> Result<CatalogAuth, String> {    let profile = state.catalog_profile(&profile_id)?;
    Ok(state.catalog_auth(&profile.id))
}

/// Guarda (o borra, con cadena vacía) las credenciales de un catálogo privado.
#[tauri::command]
fn catalog_set_auth(
    profile_id: String,
    apikey: Option<String>,
    token: Option<String>,
    state: State<'_, AppState>,
) -> Result<CatalogAuth, String> {
    let profile = state.catalog_profile(&profile_id)?;
    if let Some(value) = apikey {
        secrets::set(&secrets::catalog_apikey_id(&profile.id), &value)?;
    }
    if let Some(value) = token {
        secrets::set(&secrets::catalog_token_id(&profile.id), &value)?;
    }
    Ok(state.catalog_auth(&profile.id))
}

/// Resuelve un magnet con el proveedor activo y lo reproduce a través del
/// proxy Range. La key sale del Credential Manager: el webview nunca la envía.
#[tauri::command]
async fn player_load_magnet(
    magnet: String,
    title: Option<String>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let magnet = magnet.trim().to_string();
    if !is_magnet(&magnet) {
        return Err("eso no es un enlace magnet".into());
    }

    let (provider, key) = state.active_debrid()?;
    let _ = state
        .app
        .emit("player://status", format!("Resolviendo con {}…", provider.label()));

    let app = state.app.clone();
    let resolved = debrid::resolve(provider, &key, &magnet, &mut |message| {
        let _ = app.emit("player://status", message.to_string());
    })
    .await?;

    let visible = title
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(&resolved.filename);
    play_url(&resolved.url, Some(visible), &state)?;
    Ok(resolved.filename)
}

/// Cómo se llama un enlace pegado en la caja de texto. Lo decide Rust con la
/// misma función que usa `player_load` (`debrid::classify`), así que la UI no
/// puede tener una lista de hosters distinta a la del reproductor.
#[derive(Serialize)]
struct LinkProbe {
    /// `empty`, `magnet`, `hoster` o `direct`.
    kind: &'static str,
    /// Nombre corto del hoster (`1fichier`, `rapidgator`…) si `kind` es `hoster`.
    hoster: Option<String>,
}

#[tauri::command]
fn detect_link_kind(url: String) -> LinkProbe {
    let (kind, hoster) = debrid::classify(&url);
    LinkProbe { kind: kind.id(), hoster }
}

/// Desbloquea un enlace de hoster (1fichier, Mega, Rapidgator…) con el
/// proveedor Debrid conectado (AllDebrid, Real-Debrid o TorBox) probando en
/// cadena si el primero no soporta el hoster.
///
/// La key nunca sale del backend. Devuelve la URL directa junto con el nombre,
/// el tamaño y el release ya parseado (resolución, HDR, audio e idioma). Si el
/// hoster no está soportado, `resolved: false` para que la UI reproduzca el
/// enlace tal cual (por ejemplo un HLS público).
#[tauri::command]
async fn resolve_debrid_link(
    url: String,
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    let url = url.trim().to_string();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("indica una URL http(s) de un hoster (1fichier, Mega, Rapidgator…)".into());
    }

    // Un enlace que ya es directo (CDN de un proveedor, HLS público, archivo en
    // red) no se manda a los servicios: no hay nada que desbloquear y algunos
    // responden con errores que impedirían reproducirlo. `player_load` decide
    // igual con `debrid::needs_unlock`, así que ambos caminos coinciden.
    if !debrid::needs_unlock(&url) {
        return Ok(serde_json::json!({ "resolved": false }));
    }

    let candidates = state.debrid_candidates();
    if candidates.is_empty() {
        return Ok(serde_json::json!({
            "resolved": false,
            "note": "Conecta AllDebrid, Real-Debrid o TorBox en Ajustes → Servicios: sin cuenta no hay enlace directo que reproducir.",
        }));
    }

    let report = state.unlock_verified(&url).await;
    if let (Some(provider), Some(unlocked)) = (report.provider, report.unlocked) {
        let release = release::parse(&unlocked.filename, "", unlocked.size, &[]);
        return Ok(serde_json::json!({
            "resolved": true,
            "url": unlocked.url,
            "host": unlocked.host,
            "provider": provider.id(),
            "filename": release.filename,
            "sizeBytes": release.size_bytes,
            "sizeLabel": release.size_label,
            "summary": release.summary(),
            "streams": unlocked.streams,
            "release": release,
        }));
    }

    if report.failures.is_empty() {
        Ok(serde_json::json!({
            "resolved": false,
            "note": format!(
                "Hoster no soportado ({}): se reproduce el enlace directo.",
                report.unsupported.join(" · ")
            ),
        }))
    } else {
        Err(report.failures.join(" · "))
    }
}

/// Busca fuentes por título y las marca como cacheadas o no.
///
/// TorBox no sabe buscar por título, así que la cadena la completa Rust:
/// TMDB (título → IMDb) → Torrentio (hashes) → TorBox `checkcached`. Devuelve
/// los candidatos ordenados (cacheado, episodio, idioma, calidad, seeders) para
/// que la UI solo tenga que pintarlos; reproducir es `resolve_source`.
#[tauri::command]
async fn discover_sources(
    options: discover::DiscoverOptions,
    state: State<'_, AppState>,
) -> Result<discover::DiscoverReport, String> {
    let tmdb_key = state.secret(secrets::TMDB).ok_or_else(|| {
        "TMDB no está configurado: añade tu key en Ajustes → Servicios".to_string()
    })?;
    let torbox_key = state
        .secret(Provider::TorBox.id())
        .ok_or_else(|| "Conecta TorBox en Ajustes → Servicios para ver qué está en caché".to_string())?;

    let services = state.services();
    let mediafusion = services.mediafusion_url.trim();
    let mediafusion = if mediafusion.is_empty() { None } else { Some(mediafusion) };
    let zilean = services.zilean_url.trim();
    let zilean = if zilean.is_empty() { None } else { Some(zilean) };
    let mut addons: Vec<discover::StreamAddon> = services
        .extra_stremio_addons
        .iter()
        .filter(|addon| addon.enabled)
        .map(|addon| discover::StreamAddon {
            name: addon.name.clone(),
            url: addon.url.clone(),
        })
        .collect();
    let aiostreams = services.aiostreams_url.trim();
    if !aiostreams.is_empty() {
        addons.insert(0, discover::StreamAddon { name: "AIOStreams".into(), url: aiostreams.to_string() });
    }

    let _ = state.app.emit("player://status", "Buscando fuentes…");
    let alldebrid = state.secret(Provider::AllDebrid.id());
    // app_cache_dir() en vez de app_data_dir(): la caché de fuentes debe ser purgable.
    let cache_dir = state.app.path().app_cache_dir().ok().map(|dir| dir.join("source_cache"));
    let newznab_key = state.secret(secrets::NEWZNAB);
    let newznab_url = services.newznab_url.trim();
    let newznab = match newznab_key.as_deref().map(str::trim).filter(|key| !key.is_empty()) {
        Some(key) if !newznab_url.is_empty() => Some((newznab_url, key)),
        _ => None,
    };
    let report = discover::find(
        &tmdb_key,
        &torbox_key,
        options,
        mediafusion,
        alldebrid.as_deref(),
        zilean,
        &addons,
        cache_dir.as_deref(),
        newznab,
        Some(services.debrid.active.as_str()),
    )
    .await?;
    let _ = state.app.emit(
        "player://status",
        format!(
            "{} fuentes para «{}» ({} en caché)",
            report.candidates.len(),
            report.title.name,
            report.cached
        ),
    );
    Ok(report)
}

/// Manda a la nube un torrent o NZB que no está en caché, sin esperar a que termine.
#[tauri::command]
async fn queue_uncached_source(
    info_hash: String,
    source_type: Option<String>,
    nzb_url: Option<String>,
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    let kind = source_type.unwrap_or_else(|| "torrent".into());
    if kind == "usenet" {
        let nzb = nzb_url
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .ok_or_else(|| "el NZB no trae enlace".to_string())?;
        let key = state
            .secret(Provider::TorBox.id())
            .ok_or_else(|| "Conecta TorBox en Ajustes → Servicios".to_string())?;
        let id = debrid::torbox_enqueue_usenet(&key, nzb).await?;
        return Ok(serde_json::json!({
            "provider": "torbox",
            "status": "queued",
            "id": id,
            "label": "En cola (TorBox)",
        }));
    }

    let hash = info_hash.trim();
    let magnet = if hash.to_ascii_lowercase().starts_with("magnet:") {
        hash.to_string()
    } else {
        format!("magnet:?xt=urn:btih:{hash}")
    };
    let active = debrid::Provider::from_id(&state.services().debrid.active);
    if active == Some(debrid::Provider::AllDebrid) {
        if let Some(key) = state.secret(debrid::Provider::AllDebrid.id()) {
            let id = debrid::alldebrid_enqueue(&key, &magnet).await?;
            return Ok(serde_json::json!({
                "provider": "alldebrid",
                "status": "queued",
                "id": id,
                "label": "En cola (AllDebrid)",
            }));
        }
    }
    let key = state
        .secret(debrid::Provider::TorBox.id())
        .ok_or_else(|| "Conecta TorBox o AllDebrid en Ajustes → Servicios".to_string())?;
    let id = debrid::torbox_enqueue(&key, &magnet).await?;
    Ok(serde_json::json!({
        "provider": "torbox",
        "status": "queued",
        "id": id,
        "label": "En cola (TorBox)",
    }))
}

/// Hashes que el usuario ya tiene en su cuenta de TorBox (`mylist`).
///
/// El panel de fuentes los descarta de los candidatos de `discover_sources`
/// antes de aplicar el cupo por resolución: así un torrent añadido a mano no
/// aparece dos veces. Si TorBox falla, devuelve una lista vacía en lugar de
/// romper la ficha: el filtro sigue funcionando con lo que haya en el catálogo.
#[tauri::command]
async fn torbox_account_hashes(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let Some(key) = state.secret(Provider::TorBox.id()) else {
        return Ok(Vec::new());
    };
    Ok(debrid::torbox_account_hashes(&key).await.unwrap_or_default())
}

/// Lista unificada de la nube Debrid (TorBox torrents/usenet + AllDebrid magnets).
///
/// TorBox consulta en paralelo `torrents/mylist` y `usenet/mylist`; AllDebrid
/// se consulta a la vez que TorBox. Un proveedor sin clave no se consulta. Si
/// uno falla, su error va en `warnings` y no oculta las descargas del otro.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DebridDownloadsReport {
    items: Vec<debrid::DownloadItem>,
    warnings: Vec<String>,
}

#[tauri::command]
async fn list_debrid_downloads(state: State<'_, AppState>) -> Result<DebridDownloadsReport, String> {
    let torbox = state.secret(Provider::TorBox.id());
    let alldebrid = state.secret(Provider::AllDebrid.id());
    let (torbox_result, alldebrid_result) = tokio::join!(
        async {
            match torbox.as_deref() {
                Some(key) => debrid::list_torbox_downloads(key).await,
                None => Ok(Vec::new()),
            }
        },
        async {
            match alldebrid.as_deref() {
                Some(key) => debrid::list_alldebrid_downloads(key).await,
                None => Ok(Vec::new()),
            }
        },
    );

    let mut items = Vec::new();
    let mut warnings = Vec::new();
    match torbox_result {
        Ok(mut list) => items.append(&mut list),
        Err(err) => warnings.push(format!("TorBox: {err}")),
    }
    match alldebrid_result {
        Ok(mut list) => items.append(&mut list),
        Err(err) => warnings.push(format!("AllDebrid: {err}")),
    }

    // Descargando primero, luego listos, luego errores; empate por nombre.
    items.sort_by(|a, b| {
        let rank = |item: &debrid::DownloadItem| match item.status.as_str() {
            "downloading" => 0u8,
            "ready" => 1,
            _ => 2,
        };
        rank(a)
            .cmp(&rank(b))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(DebridDownloadsReport { items, warnings })
}

/// Enlace directo de un elemento de la nube, listo para lanzar `mpv`.
#[tauri::command]
async fn resolve_debrid_cloud_item(
    provider: String,
    kind: String,
    item_id: String,
    file_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    let provider = Provider::from_id(&provider).ok_or_else(|| "proveedor desconocido".to_string())?;
    let key = state
        .secret(provider.id())
        .ok_or_else(|| format!("Conecta {} en Ajustes → Servicios", provider.label()))?;
    let url = debrid::resolve_download(provider, &kind, &item_id, file_id.as_deref(), &key).await?;
    Ok(serde_json::json!({ "url": url }))
}

/// Elimina un elemento de la nube del proveedor indicado.
#[tauri::command]
async fn delete_debrid_cloud_item(
    provider: String,
    kind: String,
    item_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let provider = Provider::from_id(&provider).ok_or_else(|| "proveedor desconocido".to_string())?;
    let key = state
        .secret(provider.id())
        .ok_or_else(|| format!("Conecta {} en Ajustes → Servicios", provider.label()))?;
    debrid::delete_download(provider, &kind, &item_id, &key).await
}

/// Convierte el hash de un candidato en un enlace reproducible.
///
/// Prueba la caché de TorBox y, si no está, la de AllDebrid. Con `only_cached`
/// (por defecto) no añade nada a la cuenta ni gasta un slot de descarga.
/// `season` y `episode` eligen el archivo dentro de un pack de temporada.
#[tauri::command]
async fn resolve_source(
    info_hash: String,
    only_cached: Option<bool>,
    season: Option<u32>,
    episode: Option<u32>,
    source_type: Option<String>,
    nzb_url: Option<String>,
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    let key = state
        .secret(Provider::TorBox.id())
        .ok_or_else(|| "Conecta TorBox en Ajustes → Servicios".to_string())?;
    let alldebrid = state.secret(Provider::AllDebrid.id());

    let app = state.app.clone();
    let mut notify = move |message: &str| {
        let _ = app.emit("player://status", message);
    };
    let stream =
        discover::resolve(
            &key,
            &info_hash,
            only_cached.unwrap_or(true),
            &mut notify,
            alldebrid.as_deref(),
            season,
            episode,
            if source_type.as_deref() == Some("usenet") { nzb_url.as_deref() } else { None },
        )
            .await?;
    let release = release::parse(&stream.0.filename, "", stream.0.size, &[]);
    Ok(serde_json::json!({
        "provider": stream.1.id(),
        "url": stream.0.url,
        "filename": release.filename,
        "sizeBytes": release.size_bytes,
        "sizeLabel": release.size_label,
        "summary": release.summary(),
        "release": release,
    }))
}

/// Importa una carpeta compartida de 1Fichier (`/dir/…`) o de MediaFire
/// (`/folder/…`) y devuelve el JSON que el catálogo local guarda.
///
/// `kind` es `series` (por defecto) o `movies`: en modo películas cada vídeo es
/// una fuente suelta y no se exige numeración de episodio. Si la carpeta raíz
/// solo tiene subcarpetas (MediaFire), `subfolders` trae la lista para que el
/// usuario elija cuál importar; en ese caso `total` es 0.
#[tauri::command]
async fn import_folder(
    url: String,
    tmdb_id: u64,
    kind: Option<String>,
    state: State<'_, AppState>,
) -> Result<catalog_importer::ImportedFolder, String> {
    let kind = catalog_importer::MediaKind::from_id(kind.as_deref());
    let _ = state
        .app
        .emit("player://status", "Leyendo la carpeta compartida…");
    let folder = catalog_importer::import(&url, tmdb_id, kind).await?;
    let message = if !folder.subfolders.is_empty() {
        format!(
            "La carpeta tiene {} subcarpetas: elige cuál importar",
            folder.subfolders.len()
        )
    } else if folder.kind == catalog_importer::MediaKind::Movies.id() {
        format!("Carpeta importada: {} películas", folder.total)
    } else {
        format!(
            "Carpeta importada: {} episodios en {} temporadas",
            folder.total,
            folder.seasons.len()
        )
    };
    let _ = state.app.emit("player://status", message);
    Ok(folder)
}

/// Comprueba las pistas de audio reales de un enlace con `ffprobe`.
///
/// El webview resuelve antes el enlace en TorBox/AllDebrid y pide aquí el
/// sondeo: solo se leen cabeceras (12 s de tope), no el archivo entero.
#[tauri::command]
async fn probe_stream_audio(url: String, app: AppHandle) -> Result<probe::StreamProbe, String> {
    probe::probe(&app, &url).await
}

/// Da de alta una fuente ya verificada en el catálogo privado
/// (`library/imports.json`), sin duplicar el mismo hash o la misma calidad.
#[tauri::command]
fn add_to_private_catalog(
    entry: private_catalog::EntryInput,
    state: State<'_, AppState>,
) -> Result<private_catalog::AddOutcome, String> {
    private_catalog::add(&state.app, &entry)
}

#[tauri::command]
fn player_toggle_pause(app: AppHandle) -> Result<(), String> {    mpv_controller::toggle_pause(&app)
}

#[tauri::command]
fn player_seek(seconds: f64, app: AppHandle) -> Result<(), String> {
    if !seconds.is_finite() || seconds < 0.0 {
        return Err("posición inválida".into());
    }
    mpv_controller::seek(&app, seconds)
}

#[tauri::command]
fn player_set_track(kind: String, id: i64, app: AppHandle) -> Result<(), String> {
    mpv_controller::set_track(&app, &kind, id)
}

/// Volumen, velocidad y sincronización de subtítulos desde la UI.
#[tauri::command]
fn player_set_float(property: String, value: f64, app: AppHandle) -> Result<(), String> {
    mpv_controller::set_float(&app, &property, value)
}

/// Idiomas preferidos (alang/slang) aplicados en caliente desde Ajustes.
#[tauri::command]
fn player_set_string(property: String, value: String, app: AppHandle) -> Result<(), String> {
    mpv_controller::set_string(&app, &property, &value)
}

#[tauri::command]
fn player_set_mute(muted: bool, app: AppHandle) -> Result<(), String> {
    mpv_controller::set_mute(&app, muted)
}

/// Enumera los dispositivos de salida de audio (WASAPI / Core Audio).
#[tauri::command]
fn audio_devices() -> Result<Vec<mpv_controller::AudioDevice>, String> {
    audio_devices::list_render_endpoints()
}

/// Cambia el dispositivo de salida en caliente y lo guarda en settings.json.
/// `""` restablece el dispositivo por defecto de Windows.
#[tauri::command]
fn player_set_audio_device(
    device: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let device = device.trim().to_string();
    // Guardar primero: la selección queda fijada en settings.json aunque el
    // cambio en caliente falle (así el desplegable no revierte). El cambio se
    // aplicará igualmente al siguiente arranque o al reiniciar la reproducción.
    state.update_settings(|settings| {
        settings.player.audio_device = device.clone();
    })?;
    // Aplicar en caliente sobre el mpv activo (best-effort).
    if let Err(err) = mpv_controller::apply_audio_device(&app, &device) {
        eprintln!("[audio] aviso al aplicar dispositivo en caliente: {err}");
    }
    Ok(())
}

/// Cambia el diseño de altavoces en caliente y lo guarda en settings.json.
/// Modo Ahorro de Datos: recorta el demuxer de mpv en caliente.
///
/// El webview decide (tiene los ajustes y ve la red) y llama aquí antes de cada
/// carga, así que el cambio surte efecto sin reiniciar la app.
#[tauri::command]
fn player_set_data_saver(
    enabled: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let cache = state
        .settings
        .lock()
        .map(|slot| slot.player.cache_mib)
        .unwrap_or_else(|_| settings::Settings::default().player.cache_mib);
    mpv_controller::apply_data_saver(&app, enabled, cache)
}

#[tauri::command]
fn player_set_speaker_layout(
    layout: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let next = mpv_controller::SpeakerLayout::parse(&layout)
        .ok_or_else(|| format!("sistema de altavoces desconocido: {layout}"))?;
    let preset = state
        .settings
        .lock()
        .map(|slot| slot.player.eq_preset.clone())
        .unwrap_or_else(|_| settings::EQ_STANDARD.to_string());
    let exclusive = state
        .settings
        .lock()
        .map(|slot| {
            mpv_controller::AudioExclusive::parse(&slot.player.audio_exclusive).unwrap_or_default()
        })
        .unwrap_or_default();

    mpv_controller::apply_speaker_layout(&app, next, exclusive)?;
    // Con bitstream decodifica el AVR: no hay filtros que instalar. Al volver a
    // PCM se recupera la ecualización guardada.
    let filters = if next == mpv_controller::SpeakerLayout::Passthrough {
        ""
    } else {
        mpv_controller::eq_filter_string(&preset)
    };
    mpv_controller::set_audio_filters(&app, filters)?;

    state.update_settings(|settings| {
        settings.player.speaker_layout = next.id().to_string();
    })?;
    Ok(())
}

/// Cambia la exclusividad WASAPI en caliente y la guarda en settings.json.
///
/// Con bitstream (passthrough) el modo exclusivo es lo que deja pasar el
/// AC3/DTS/TrueHD sin remuestrear hasta el AVR/barra por HDMI/eARC.
#[tauri::command]
fn player_set_audio_exclusive(
    mode: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let next = mpv_controller::AudioExclusive::parse(&mode)
        .ok_or_else(|| format!("modo exclusivo desconocido: {mode}"))?;
    let layout = state
        .settings
        .lock()
        .map(|slot| {
            mpv_controller::SpeakerLayout::parse(&slot.player.speaker_layout).unwrap_or_default()
        })
        .unwrap_or_default();
    mpv_controller::apply_audio_exclusive(&app, layout, next)?;
    state.update_settings(|settings| {
        settings.player.audio_exclusive = next.id().to_string();
    })?;
    Ok(())
}

/// Aplica una ecualización en caliente sobre el mpv activo y la guarda.
#[tauri::command]
fn set_mpv_eq_preset(
    preset: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let next = mpv_controller::EqPreset::parse(&preset)
        .ok_or_else(|| format!("ecualización desconocida: {preset}"))?;
    let layout = state
        .settings
        .lock()
        .map(|slot| slot.player.speaker_layout.clone())
        .unwrap_or_else(|_| settings::SPEAKER_AUTO.to_string());
    if mpv_controller::SpeakerLayout::parse(&layout)
        == Some(mpv_controller::SpeakerLayout::Passthrough)
    {
        return Err("La ecualización no está disponible en modo Passthrough".into());
    }

    mpv_controller::set_audio_filters(&app, next.filter())?;
    state.update_settings(|settings| {
        settings.player.eq_preset = next.id().to_string();
    })?;
    Ok(())
}

/// Carpeta local de la app anterior al renombrado.
const LEGACY_LOCAL_DIR: &str = "com.mireproductor.app";
/// Carpeta local de esta versión (coincide con el identifier de `tauri.conf.json`).
const LOCAL_DIR: &str = "com.trvideos.desktop";

/// Copia recursiva simple (no sigue enlaces, no falla por un fichero bloqueado).
fn copy_tree(from: &std::path::Path, to: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(from) else {
        return;
    };
    let _ = std::fs::create_dir_all(to);
    for entry in entries.flatten() {
        let path = entry.path();
        let dest = to.join(entry.file_name());
        if path.is_dir() {
            copy_tree(&path, &dest);
        } else {
            let _ = std::fs::copy(&path, &dest);
        }
    }
}

/// Hereda el perfil local de la versión anterior: ahí vive el WebView2 con
/// «Mi Lista», «Continuar viendo» y los catálogos en `localStorage`. Sin esto,
/// renombrar la app vaciaría esas listas al cambiar el identificador.
fn inherit_legacy_local_data() {
    let Ok(local) = std::env::var("LOCALAPPDATA") else {
        return;
    };
    let root = std::path::PathBuf::from(local);
    let target = root.join(LOCAL_DIR);
    let legacy = root.join(LEGACY_LOCAL_DIR);
    if target.exists() || !legacy.exists() {
        return;
    }
    copy_tree(&legacy, &target);
}

fn main() {
    // Antes de crear la ventana: si no hay perfil nuevo, se hereda el antiguo.
    inherit_legacy_local_data();
    tauri::Builder::default()
        .plugin(tauri_plugin_libmpv::init())
        .setup(|app| {
            let app_handle = app.handle().clone();
            let prefs = settings::load(&app_handle);

            app.manage(AppState {
                app: app_handle.clone(),
                proxy: Mutex::new(None),
                env: env_config::load(),
                settings: Mutex::new(prefs.clone()),
            });

            let profile = mpv_controller::MpvHomeCinemaProfile {
                hardware_decoding: prefs.player.hardware_decoding,
                speaker_layout: mpv_controller::SpeakerLayout::parse(&prefs.player.speaker_layout)
                    .unwrap_or_default(),
                eq_preset: mpv_controller::EqPreset::parse(&prefs.player.eq_preset)
                    .unwrap_or_default(),
                audio_exclusive: mpv_controller::AudioExclusive::parse(
                    &prefs.player.audio_exclusive,
                )
                .unwrap_or_default(),
                cache_size_mib: prefs.player.cache_mib,
                audio_device: prefs.player.audio_device.clone(),
                audio_lang: prefs.player.audio_lang.clone(),
                sub_lang: prefs.player.sub_lang.clone(),
                data_saver: prefs.player.max_playback_quality != settings::PLAYBACK_QUALITY_AUTO,
            };
            let config = mpv_controller::build_mpv_config(&profile);

            // Modo ventana garantizado: Windows puede restaurar el marco maximizado.
            if let Some(window) = app.get_webview_window(mpv_controller::WINDOW) {
                let _ = window.unmaximize();
                let _ = window.set_size(tauri::LogicalSize::new(1280.0, 720.0));
                let _ = window.center();
            }

            match app_handle.mpv().init(config, mpv_controller::WINDOW) {
                Ok(_) => mpv_controller::start_poller(app_handle),
                Err(err) => {
                    let _ = app_handle.emit(
                        "player://error",
                        format!("No se pudo iniciar libmpv: {err}"),
                    );
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            player_load,
            player_load_magnet,
            player_stop,
            catalog_load,
            library_load,
            library_save,
            player_toggle_pause,
            player_seek,
            player_set_track,
            player_set_speaker_layout,
            player_set_audio_exclusive,
            player_set_data_saver,
            player_set_audio_device,
            audio_devices,
            set_mpv_eq_preset,
            player_set_float,
            player_set_string,
            player_set_mute,
            settings_get,
            settings_save,
            settings_reset,
            settings_path,
            secret_status,
            secret_set,
            secret_clear,
            service_test,
            tmdb_request,
            detect_link_kind,
            resolve_debrid_link,
            discover_sources,
            resolve_source,
            queue_uncached_source,
            torbox_account_hashes,
            list_debrid_downloads,
            resolve_debrid_cloud_item,
            delete_debrid_cloud_item,
            import_folder,
            probe_stream_audio,
            add_to_private_catalog,
            catalog_auth_status,
            catalog_set_auth,
            trakt_playback,
            trakt_scrobble,
            nebula_refresh_catalog,
            nebula_title_sources,
            nebula_resolve_uri
        ])
        .run(tauri::generate_context!())
        .expect("error al arrancar Tauri");
}

#[cfg(test)]
mod tests {
    use super::{probe_stream, ProbeFailure};

    /// Diagnóstico manual contra enlaces reales del proveedor:
    /// `$env:PROBE_URL="https://…"; cargo test --bin Nebula sondea -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "requiere PROBE_URL"]
    async fn sondea_un_enlace_real() {
        let url = std::env::var("PROBE_URL").expect("falta PROBE_URL");
        match probe_stream(&url).await {
            Ok(()) => println!("el enlace entrega vídeo"),
            Err(ProbeFailure::Timeout) => println!("el enlace no respondió"),
            Err(ProbeFailure::Broken(note)) => println!("el enlace está roto: {note}"),
        }
    }
}

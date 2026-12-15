//! Comprobación del audio real de una fuente.
//!
//! Los enlaces de TorBox/AllDebrid apuntan al archivo original, así que el
//! nombre del release no siempre dice la verdad sobre el doblaje. Antes de dar
//! una fuente por «castellano» se leen sus pistas de audio:
//!
//! 1. Con `ffprobe`, si está instalado:
//!
//! ```text
//! ffprobe -v quiet -print_format json -show_streams -show_format <url>
//! ```
//!
//! 2. Si no hay `ffprobe` (la app no lo necesita para reproducir), se usa el
//!    `libmpv` que ya va incrustado: se crea una instancia de audio sin
//!    ventana, se carga el enlace y se lee la propiedad `track-list`. Así la
//!    verificación funciona en cualquier equipo, sin instalar nada.
//!
//! No se descarga el archivo: ambos lectores piden las cabeceras por HTTP Range
//! y cortan el análisis a los primeros megabytes (`-probesize` /
//! `-analyzeduration` en ffprobe, `demuxer-lavf-probesize` en mpv) para que una
//! película de 60 GB no gaste datos. Todo el proceso tiene un tope de
//! [`TIMEOUT_SECS`] segundos.
//!
//! El binario de `ffprobe` se busca en el `PATH` y, si no está, junto al
//! ejecutable, en los recursos de la app, en las carpetas típicas de `mpv` y en
//! las instalaciones de FFmpeg de WinGet/Scoop/Chocolatey.

use indexmap::IndexMap;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use tauri_plugin_libmpv::{MpvConfig, MpvExt};

/// Un `ffprobe` colgado no debe dejar la ficha bloqueada para siempre.
const TIMEOUT_SECS: u64 = 12;
/// Cabeceras suficientes para el índice y las pistas: 3 MB.
const PROBE_SIZE: &str = "3M";
/// 3 s de análisis como mucho (en microsegundos, como pide ffmpeg).
const ANALYZE_DURATION: &str = "3000000";
const FFPROBE_EXE: &str = if cfg!(windows) { "ffprobe.exe" } else { "ffprobe" };
/// User-Agent de las peticiones: algunos CDN bloquean el de ffmpeg.
const AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 TRVideos/0.1";
/// Cada sondeo con libmpv usa un identificador propio (no toca al reproductor).
static PROBE_SEQ: AtomicU64 = AtomicU64::new(0);
/// Cada cuánto se pregunta a libmpv por las pistas ya demuxeables.
const MPV_POLL_MS: u64 = 120;

/// Una pista de audio del contenedor.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AudioTrack {
    /// Índice de la pista en el contenedor (`streams[].index`).
    pub index: i64,
    /// `ac3`, `eac3`, `dts`, `aac`, `truehd`…
    pub codec_name: String,
    /// 2, 6, 8… (0 si el contenedor no lo declara).
    pub channels: u32,
    /// Etiqueta ISO-639 del contenedor (`spa`, `es`, `eng`…). Vacía si no hay.
    pub language: String,
    /// Título/descripción de la pista (`Castellano 5.1`, `Español Latino`…).
    pub title: String,
    /// La pista es español peninsular (o español sin región, a confirmar).
    pub has_castellano: bool,
}

/// Resultado de inspeccionar una fuente.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StreamProbe {
    /// `confirmed_es`, `ambiguous_es` o `no_es`.
    pub status: String,
    pub tracks: Vec<AudioTrack>,
}

/// Lo que se ha podido deducir de una pista.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spanish {
    /// Español de España explícito (`es-ES`, «Castellano», «España»).
    Castellano,
    /// Español sin región (`spa`/`es` sin más datos): hay que confirmarlo.
    Ambiguous,
    /// Español de Latinoamérica (`es-419`, «Latino», «MX»…).
    Latino,
    /// Ni español ni nada parecido.
    None,
}

/// Inspecciona `url` y clasifica sus pistas de audio.
///
/// Primero prueba `ffprobe` (si está instalado); si no aparece, usa el `libmpv`
/// incrustado, que lee las mismas cabeceras sin depender de nada externo.
pub async fn probe(app: &AppHandle, url: &str) -> Result<StreamProbe, String> {
    let url = url.trim();
    if url.is_empty() {
        return Err("no hay ningún enlace que comprobar".into());
    }
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("solo se pueden comprobar enlaces http(s) directos".into());
    }

    // 1) `ffprobe` manda si está: su salida trae las etiquetas tal cual.
    let mut ffprobe_error: Option<String> = None;
    for program in programs(app) {
        match run(&program, url).await {
            Ok(json) => return parse_streams(&json),
            // Sin este binario se prueba el siguiente candidato.
            Err(RunError::Missing) => continue,
            Err(RunError::Failed(message)) => {
                ffprobe_error = Some(message);
                break;
            }
        }
    }

    // 2) Sin `ffprobe` se sondea con el reproductor que ya lleva la app.
    match mpv_probe(app, url).await {
        Ok(probe) => Ok(probe),
        // El error de ffprobe suele ser más concreto (401, 403, timeout…).
        Err(mpv_error) => Err(ffprobe_error.unwrap_or(mpv_error)),
    }
}

/// Sondea el enlace con una instancia de libmpv sin ventana.
///
/// `video=no` hace que el plugin no incruste nada: mpv abre el contenedor en
/// segundo plano, demuxea las cabeceras y ahí se lee `track-list`.
async fn mpv_probe(app: &AppHandle, url: &str) -> Result<StreamProbe, String> {
    let label = format!("probe-{}", PROBE_SEQ.fetch_add(1, Ordering::Relaxed));
    let mut initial_options: IndexMap<String, Value> = IndexMap::new();
    let mut opt = |key: &str, value: Value| {
        initial_options.insert(key.to_string(), value);
    };
    // La marca que hace que el plugin no busque ventana donde incrustarse.
    opt("video", json!("no"));
    opt("vo", json!("null"));
    opt("ao", json!("null"));
    opt("force-window", json!("no"));
    // Sin config del usuario, sin scripts, sin OSD: un demuxer y ya.
    opt("idle", json!("yes"));
    opt("config", json!("no"));
    opt("load-scripts", json!("no"));
    opt("terminal", json!("no"));
    opt("msg-level", json!("all=no"));
    opt("input-default-bindings", json!("no"));
    opt("osc", json!("no"));
    opt("osd-level", json!("0"));
    opt("ytdl", json!("no"));
    // En pausa desde el principio: no se reproduce nada, solo se lee.
    opt("pause", json!("yes"));
    opt("cache", json!("no"));
    opt("demuxer-readahead-secs", json!("0"));
    opt("demuxer-max-bytes", json!("2MiB"));
    // Solo las cabeceras: 3 MB / 3 s, igual que con ffprobe.
    opt("demuxer-lavf-probesize", json!(3_145_728));
    opt("demuxer-lavf-analyzeduration", json!(3));
    opt("network-timeout", json!("10"));
    opt("user-agent", json!(AGENT));

    let config = MpvConfig { initial_options, observed_properties: IndexMap::new() };
    if let Err(err) = app.mpv().init(config, &label) {
        return Err(format!("no pude abrir el lector de pistas de libmpv: {err}"));
    }

    // Pase lo que pase, la instancia de sondeo no se queda viva.
    let result = load_and_read(app, &label, url).await;
    let _ = app.mpv().destroy(&label);
    result
}

/// Carga el enlace y espera a que mpv publique `track-list`.
async fn load_and_read(app: &AppHandle, label: &str, url: &str) -> Result<StreamProbe, String> {
    app.mpv()
        .command("loadfile", &vec![json!(url), json!("replace")], label)
        .map_err(|err| format!("libmpv no pudo abrir el enlace: {err}"))?;

    let started = Instant::now();
    let limit = Duration::from_secs(TIMEOUT_SECS);
    // mpv puede publicar el vídeo un instante antes que el audio: no se da por
    // «sin audio» hasta que pasan unos ciclos sin que aparezca ninguna pista.
    let mut no_audio_since: Option<Instant> = None;
    loop {
        // `track-list/count` cuenta vídeo y subtítulos: sirve para distinguir
        // «aún cargando» de «cargado pero sin audio».
        let Some(total) = property(app, label, "track-list/count")
            .and_then(|text| text.trim().parse::<i64>().ok())
        else {
            tokio::time::sleep(Duration::from_millis(MPV_POLL_MS)).await;
            if started.elapsed() >= limit {
                return Err(slow_link());
            }
            continue;
        };
        let tracks = tracks_now(app, label);
        if !tracks.is_empty() {
            return Ok(StreamProbe { status: status_of(&tracks).to_string(), tracks });
        }
        if total > 0 {
            let since = *no_audio_since.get_or_insert_with(Instant::now);
            if since.elapsed() > Duration::from_millis(900) {
                return Err("el archivo no tiene ninguna pista de audio".into());
            }
        } else {
            no_audio_since = None;
        }
        // Si mpv vuelve a estar en reposo sin nada cargado, el enlace no abre.
        if started.elapsed() > Duration::from_millis(1500)
            && property(app, label, "idle-active").as_deref() == Some("yes")
        {
            return Err(
                "libmpv no pudo abrir el enlace: puede haber caducado, no ser un vídeo o el CDN lo bloquea"
                    .into(),
            );
        }
        if started.elapsed() >= limit {
            return Err(slow_link());
        }
        tokio::time::sleep(Duration::from_millis(MPV_POLL_MS)).await;
    }
}

fn slow_link() -> String {
    format!(
        "no pude leer las pistas de audio en {TIMEOUT_SECS} s: el enlace no responde o no acepta lecturas parciales"
    )
}

/// Pistas de audio que mpv ya conoce del archivo cargado.
fn tracks_now(app: &AppHandle, label: &str) -> Vec<AudioTrack> {
    let Some(count) = property(app, label, "track-list/count")
        .and_then(|text| text.trim().parse::<i64>().ok())
    else {
        return Vec::new();
    };

    let mut tracks = Vec::new();
    for slot in 0..count.max(0) {
        let at = |name: &str| property(app, label, &format!("track-list/{slot}/{name}"));
        if at("type").as_deref() != Some("audio") {
            continue;
        }
        let language = at("lang").unwrap_or_default();
        let title = at("title").unwrap_or_default();
        let spanish = classify(&language, &title);
        tracks.push(AudioTrack {
            index: at("id").and_then(|text| text.trim().parse::<i64>().ok()).unwrap_or(slot),
            codec_name: at("codec").unwrap_or_default().trim().to_string(),
            channels: at("demux-channel-count")
                .and_then(|text| text.trim().parse::<u32>().ok())
                .or_else(|| at("demux-channels").as_deref().and_then(channels_of_label))
                .unwrap_or(0),
            language: language.trim().to_string(),
            title: title.trim().to_string(),
            has_castellano: matches!(spanish, Spanish::Castellano | Spanish::Ambiguous),
        });
    }
    tracks
}

/// Propiedad de mpv como texto (`None` si todavía no existe).
fn property(app: &AppHandle, label: &str, name: &str) -> Option<String> {
    match app.mpv().get_property(name.to_string(), "string".to_string(), label).ok()? {
        Value::String(text) => Some(text),
        Value::Null => None,
        other => Some(other.to_string()),
    }
}

/// `demux-channels` de mpv («mono», «stereo», «5.1») a número de canales.
fn channels_of_label(label: &str) -> Option<u32> {
    let text = label.trim().to_ascii_lowercase();
    match text.as_str() {
        "mono" => return Some(1),
        "stereo" => return Some(2),
        _ => {}
    }
    let mut parts = text.split('.');
    let mains: u32 = parts.next()?.chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok()?;
    // «5.1» = 5 principales + LFE; «2.0» = 2.
    let lfe = parts.next().and_then(|part| part.chars().next()).map(|ch| ch == '1' || ch == '4');
    Some(mains + lfe.unwrap_or(false) as u32)
}

/// Binarios a probar, en orden: primero el del `PATH`.
fn programs(app: &AppHandle) -> Vec<PathBuf> {
    let mut out = vec![PathBuf::from("ffprobe")];
    let fixed = candidate_files(app);
    out.extend(fixed.iter().filter(|path| path.exists()).cloned());
    // Rutas que cambian de nombre con cada versión (WinGet, Scoop): solo se
    // recorren si las rutas fijas no han dado nada.
    if out.len() == 1 {
        out.extend(scanned_files());
    }
    out
}

/// Copias de `ffprobe` junto a los sitios donde suele vivir.
fn candidate_files(app: &AppHandle) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join(FFPROBE_EXE));
            out.push(dir.join("bin").join(FFPROBE_EXE));
        }
    }
    if let Ok(resources) = app.path().resource_dir() {
        out.push(resources.join(FFPROBE_EXE));
        out.push(resources.join("bin").join(FFPROBE_EXE));
        out.push(resources.join("lib").join(FFPROBE_EXE));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let base = PathBuf::from(local);
        out.push(base.join("Programs").join("mpv").join(FFPROBE_EXE));
        out.push(base.join("Programs").join("ffmpeg").join("bin").join(FFPROBE_EXE));
        out.push(base.join("Microsoft").join("WinGet").join("Links").join(FFPROBE_EXE));
    }
    if let Some(user) = std::env::var_os("USERPROFILE") {
        let base = PathBuf::from(user);
        out.push(base.join("scoop").join("shims").join(FFPROBE_EXE));
        out.push(
            base.join("scoop").join("apps").join("ffmpeg").join("current").join("bin").join(FFPROBE_EXE),
        );
    }
    if let Some(program_files) = std::env::var_os("ProgramFiles") {
        out.push(PathBuf::from(&program_files).join("mpv").join(FFPROBE_EXE));
        out.push(PathBuf::from(program_files).join("ffmpeg").join("bin").join(FFPROBE_EXE));
    }
    out.push(PathBuf::from(r"C:\ProgramData\chocolatey\bin").join(FFPROBE_EXE));
    out.push(PathBuf::from(r"C:\ffmpeg\bin").join(FFPROBE_EXE));
    out.push(PathBuf::from(r"C:\mpv").join(FFPROBE_EXE));
    out
}

/// Busca `ffprobe.exe` dentro de las carpetas versionadas de WinGet y Scoop.
fn scanned_files() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let base = PathBuf::from(local);
        roots.push(base.join("Microsoft").join("WinGet").join("Packages"));
        roots.push(base.join("Programs"));
    }
    if let Some(user) = std::env::var_os("USERPROFILE") {
        roots.push(PathBuf::from(user).join("scoop").join("apps"));
    }
    roots
        .iter()
        .filter_map(|root| find_below(root, 4))
        .collect()
}

/// Primer `ffprobe` que aparezca bajo `root`, como mucho `depth` niveles.
fn find_below(root: &Path, depth: usize) -> Option<PathBuf> {
    if depth == 0 || !root.is_dir() {
        return None;
    }
    let entries = std::fs::read_dir(root).ok()?;
    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            dirs.push(path);
        } else if path
            .file_name()
            .map(|name| name.to_string_lossy().eq_ignore_ascii_case(FFPROBE_EXE))
            .unwrap_or(false)
        {
            return Some(path);
        }
    }
    dirs.into_iter().find_map(|dir| find_below(&dir, depth - 1))
}

enum RunError {
    /// El binario no existe en esa ruta (`NotFound` al lanzarlo).
    Missing,
    /// Existe pero falló, tardó demasiado o devolvió algo ilegible.
    Failed(String),
}

async fn run(program: &std::path::Path, url: &str) -> Result<String, RunError> {
    match execute(program, url, true).await {
        // Un ffprobe antiguo puede no conocer el AVOption del User-Agent:
        // se reintenta con el comando mínimo que pide el usuario.
        Err(RunError::Failed(message))
            if message.contains("Unrecognized option") || message.contains("Option not found") =>
        {
            execute(program, url, false).await
        }
        other => other,
    }
}

async fn execute(
    program: &std::path::Path,
    url: &str,
    with_agent: bool,
) -> Result<String, RunError> {
    let mut command = tokio::process::Command::new(program);
    command
        .arg("-v")
        .arg("quiet")
        .arg("-print_format")
        .arg("json")
        .arg("-show_streams")
        .arg("-show_format")
        // Sin esto un archivo con el índice al final se descargaría entero.
        .arg("-probesize")
        .arg(PROBE_SIZE)
        .arg("-analyzeduration")
        .arg(ANALYZE_DURATION);
    if with_agent {
        // Muchos CDN rechazan el «Lavf/…» por defecto de ffmpeg.
        command.arg("-user_agent").arg(AGENT);
    }
    command
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // Si se agota el tiempo, el hijo se mata al soltar el future.
        .kill_on_drop(true);

    let child = match command.spawn() {
        Ok(child) => child,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Err(RunError::Missing),
        Err(err) => {
            return Err(RunError::Failed(format!(
                "no pude lanzar ffprobe ({}): {err}",
                program.display()
            )))
        }
    };

    let output = match tokio::time::timeout(
        Duration::from_secs(TIMEOUT_SECS),
        child.wait_with_output(),
    )
    .await
    {
        Ok(Ok(output)) => output,
        Ok(Err(err)) => {
            return Err(RunError::Failed(format!("ffprobe falló al leer el enlace: {err}")))
        }
        Err(_) => {
            return Err(RunError::Failed(format!(
                "ffprobe tardó más de {TIMEOUT_SECS} s en responder: el enlace no acepta lecturas parciales"
            )))
        }
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = stderr
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let detail: String = detail.chars().take(400).collect();
        let detail = if detail.is_empty() { "sin detalle" } else { &detail };
        return Err(RunError::Failed(format!("ffprobe no pudo abrir el enlace: {detail}")));
    }

    String::from_utf8(output.stdout)
        .map_err(|_| RunError::Failed("ffprobe devolvió texto no UTF-8".into()))
}

/// Interpreta la salida de `ffprobe -print_format json -show_streams`.
fn parse_streams(json: &str) -> Result<StreamProbe, String> {
    let value: Value = serde_json::from_str(json)
        .map_err(|err| format!("ffprobe devolvió un JSON ilegible: {err}"))?;
    let streams = value
        .get("streams")
        .and_then(Value::as_array)
        .ok_or_else(|| "ffprobe no devolvió pistas: el enlace no parece un vídeo".to_string())?;

    let tracks: Vec<AudioTrack> = streams
        .iter()
        .filter(|stream| stream.get("codec_type").and_then(Value::as_str) == Some("audio"))
        .map(track_of)
        .collect();

    if tracks.is_empty() {
        return Err("el archivo no tiene ninguna pista de audio".into());
    }
    Ok(StreamProbe { status: status_of(&tracks).to_string(), tracks })
}

fn track_of(stream: &Value) -> AudioTrack {
    let language = tag(stream, "language");
    let title = tag(stream, "title");
    let spanish = classify(&language, &title);
    AudioTrack {
        index: stream.get("index").and_then(Value::as_i64).unwrap_or(-1),
        codec_name: stream
            .get("codec_name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string(),
        channels: stream
            .get("channels")
            .and_then(Value::as_u64)
            .map(|value| value.min(u64::from(u32::MAX)) as u32)
            .unwrap_or(0),
        language,
        title,
        has_castellano: matches!(spanish, Spanish::Castellano | Spanish::Ambiguous),
    }
}

/// Tag del contenedor, sin distinguir mayúsculas (`language`, `LANGUAGE`…).
fn tag(stream: &Value, name: &str) -> String {
    let Some(tags) = stream.get("tags").and_then(Value::as_object) else {
        return String::new();
    };
    tags.iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .and_then(|(_, value)| value.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_string()
}

/// Código ISO normalizado: minúsculas y `_` como `-` (`es_ES` → `es-es`).
fn lang_code(raw: &str) -> String {
    raw.trim().to_ascii_lowercase().replace('_', "-")
}

fn is_spanish_lang(code: &str) -> bool {
    matches!(code, "spa" | "es" | "esp") || code.starts_with("es-")
}

/// Español de Latinoamérica. `es-419` y variantes regionales; `es-es` no.
fn is_latino_lang(code: &str) -> bool {
    (code.starts_with("es-") && code != "es-es")
        || matches!(code, "es-la" | "eslat" | "lat")
}

fn is_latino_title(title: &str) -> bool {
    let text = title.to_lowercase();
    text.contains("latino")
        || text.contains("latin")
        || text.contains("latam")
        || text.contains("es-419")
        || text.contains("es_419")
        || text.contains("mexic")
        || text.contains("méxico")
        || text.contains("mejico")
        || word(&text, "lat")
        || word(&text, "mx")
}

fn is_castellano_title(title: &str) -> bool {
    let text = title.to_lowercase();
    text.contains("castellano")
        || text.contains("españa")
        || text.contains("espana")
        || text.contains("es-es")
        || text.contains("es_es")
        || word(&text, "esp")
        || word(&text, "spa")
}

/// «Español» a secas: puede ser castellano o latino, hay que mirar el resto.
fn is_spanish_title(title: &str) -> bool {
    let text = title.to_lowercase();
    text.contains("español") || text.contains("espanol") || is_castellano_title(&text)
}

/// Palabra suelta dentro de un texto (`lat` no cuenta dentro de «platinum»).
fn word(text: &str, needle: &str) -> bool {
    text.split(|ch: char| !ch.is_alphanumeric())
        .any(|part| part == needle)
}

/// Clasifica una pista por su `language` y su `title`.
fn classify(language: &str, title: &str) -> Spanish {
    let code = lang_code(language);
    let spanish = is_spanish_lang(&code) || is_spanish_title(title);
    if !spanish {
        return Spanish::None;
    }
    // «Español Latino» lleva «español» pero el título manda.
    if is_latino_lang(&code) || is_latino_title(title) {
        return Spanish::Latino;
    }
    if code == "es-es" || is_castellano_title(title) {
        return Spanish::Castellano;
    }
    Spanish::Ambiguous
}

/// Estado global: el mejor que tenga alguna pista.
fn status_of(tracks: &[AudioTrack]) -> &'static str {
    let tags: Vec<Spanish> = tracks
        .iter()
        .map(|track| classify(&track.language, &track.title))
        .collect();
    if tags.contains(&Spanish::Castellano) {
        "confirmed_es"
    } else if tags.contains(&Spanish::Ambiguous) {
        "ambiguous_es"
    } else {
        "no_es"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
        "streams": [
            { "index": 0, "codec_type": "video", "codec_name": "hevc" },
            { "index": 1, "codec_type": "audio", "codec_name": "ac3", "channels": 6,
              "tags": { "language": "spa", "title": "Castellano 5.1" } },
            { "index": 2, "codec_type": "audio", "codec_name": "eac3", "channels": 6,
              "tags": { "language": "eng", "title": "English" } }
        ]
    }"#;

    #[test]
    fn lee_las_pistas_y_confirma_el_castellano_claro() {
        let probe = parse_streams(SAMPLE).unwrap();
        assert_eq!(probe.status, "confirmed_es");
        assert_eq!(probe.tracks.len(), 2);
        assert_eq!(probe.tracks[0].index, 1);
        assert_eq!(probe.tracks[0].codec_name, "ac3");
        assert_eq!(probe.tracks[0].channels, 6);
        assert_eq!(probe.tracks[0].language, "spa");
        assert!(probe.tracks[0].has_castellano);
        assert!(!probe.tracks[1].has_castellano);
    }

    #[test]
    fn un_spa_sin_region_pide_confirmacion() {
        let json = r#"{ "streams": [
            { "index": 1, "codec_type": "audio", "codec_name": "aac", "channels": 2,
              "tags": { "language": "spa" } }
        ] }"#;
        let probe = parse_streams(json).unwrap();
        assert_eq!(probe.status, "ambiguous_es");
        assert!(probe.tracks[0].has_castellano);
    }

    #[test]
    fn el_latino_no_cuenta_como_castellano() {
        for title in ["Español Latino", "Latino 5.1", "Español (México)", "Latin Spanish"] {
            let json = format!(
                r#"{{ "streams": [{{ "index": 1, "codec_type": "audio", "codec_name": "ac3",
                    "channels": 6, "tags": {{ "language": "spa", "title": "{title}" }} }}] }}"#
            );
            let probe = parse_streams(&json).unwrap();
            assert_eq!(probe.status, "no_es", "{title}");
            assert!(!probe.tracks[0].has_castellano, "{title}");
        }
        // `es-419` es latino aunque no haya título.
        let json = r#"{ "streams": [
            { "index": 1, "codec_type": "audio", "codec_name": "ac3", "channels": 6,
              "tags": { "language": "es-419" } }
        ] }"#;
        assert_eq!(parse_streams(json).unwrap().status, "no_es");
    }

    #[test]
    fn es_es_o_espana_confirman_sin_titulo() {
        for code in ["es-ES", "es_es", "spa"] {
            let json = format!(
                r#"{{ "streams": [{{ "index": 1, "codec_type": "audio", "codec_name": "truehd",
                    "channels": 8, "tags": {{ "language": "{code}", "title": "España" }} }}] }}"#
            );
            assert_eq!(parse_streams(&json).unwrap().status, "confirmed_es", "{code}");
        }
    }

    #[test]
    fn sin_audio_es_no_hay_nada_que_confirmar() {
        let json = r#"{ "streams": [
            { "index": 1, "codec_type": "audio", "codec_name": "aac", "channels": 2,
              "tags": { "language": "eng" } }
        ] }"#;
        let probe = parse_streams(json).unwrap();
        assert_eq!(probe.status, "no_es");
        assert!(!probe.tracks[0].has_castellano);
    }

    #[test]
    fn un_archivo_sin_audio_es_un_error_explicado() {
        let json = r#"{ "streams": [ { "index": 0, "codec_type": "video" } ] }"#;
        let error = parse_streams(json).unwrap_err();
        assert!(error.contains("pista de audio"), "{error}");
        assert!(parse_streams("no json").is_err());
    }

    #[test]
    fn los_tags_no_distinguen_mayusculas() {
        let json = r#"{ "streams": [
            { "index": 2, "codec_type": "audio", "codec_name": "dts", "channels": 6,
              "tags": { "LANGUAGE": "es-ES", "Title": "Castellano DTS" } }
        ] }"#;
        let probe = parse_streams(json).unwrap();
        assert_eq!(probe.tracks[0].language, "es-ES");
        assert_eq!(probe.tracks[0].title, "Castellano DTS");
        assert_eq!(probe.status, "confirmed_es");
    }

    /// mpv no da el número de canales: solo `demux-channels` («5.1»).
    #[test]
    fn traduce_los_canales_que_da_mpv() {
        assert_eq!(channels_of_label("mono"), Some(1));
        assert_eq!(channels_of_label("stereo"), Some(2));
        assert_eq!(channels_of_label("2.0"), Some(2));
        assert_eq!(channels_of_label("5.1"), Some(6));
        assert_eq!(channels_of_label("5.1(side)"), Some(6));
        assert_eq!(channels_of_label("7.1"), Some(8));
        assert_eq!(channels_of_label(""), None);
    }
}

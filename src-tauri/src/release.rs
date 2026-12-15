//! Parser de nombres de release: resolución, HDR, audio e idioma.
//!
//! Trabaja solo con texto (el nombre del archivo y la línea de audio que añaden
//! algunos agregadores), así que sirve tanto para los streams de DMM como para
//! los hosters desbloqueados con AllDebrid.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    #[serde(rename = "sd")]
    Sd,
    #[serde(rename = "720p")]
    P720,
    #[serde(rename = "1080p")]
    P1080,
    #[serde(rename = "4k")]
    Uhd,
}

impl Tier {
    pub fn label(self) -> &'static str {
        match self {
            Tier::Uhd => "2160p",
            Tier::P1080 => "1080p",
            Tier::P720 => "720p",
            Tier::Sd => "SD",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Castellano,
    Dual,
    Latino,
    Vo,
}

impl Language {
    pub fn label(self) -> &'static str {
        match self {
            Language::Castellano => "Castellano",
            Language::Dual => "Dual",
            Language::Latino => "Latino",
            Language::Vo => "VO",
        }
    }

    /// Castellano y Dual son el grupo doblado al español.
    #[allow(dead_code)] // lo usará el ranking de fuentes DMM al restaurarse
    pub fn is_spanish(self) -> bool {
        matches!(self, Language::Castellano | Language::Dual)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub filename: String,
    pub size_bytes: u64,
    pub size_label: String,
    pub tier: Tier,
    pub resolution: String,
    /// "Dolby Vision", "HDR10+", "HDR10", "HLG"…
    pub hdr: Vec<String>,
    /// "Dolby Atmos 7.1", "DTS-HD MA", "Dolby Digital 5.1"…
    pub audio: Vec<String>,
    pub audio_label: String,
    pub language: Language,
    pub language_label: String,
}

impl Release {
    /// "2160p · Dolby Vision · Dolby Atmos 7.1 · Castellano" para los avisos.
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if !self.resolution.is_empty() {
            parts.push(self.resolution.clone());
        }
        parts.extend(self.hdr.iter().cloned());
        if !self.audio.is_empty() {
            parts.push(self.audio.join(" / "));
        }
        // "VO" es la ausencia de evidencia, no un dato: mejor no mostrarlo.
        if self.language != Language::Vo {
            parts.push(self.language_label.clone());
        }
        parts.join(" · ")
    }
}

/// Tamaño legible en unidades decimales (las que muestran los agregadores).
pub fn human_size(bytes: u64) -> String {
    if bytes == 0 {
        return "—".to_string();
    }
    let value = bytes as f64;
    if value >= 1e12 {
        format!("{:.2} TB", value / 1e12)
    } else if value >= 1e9 {
        format!("{:.2} GB", value / 1e9)
    } else if value >= 1e6 {
        format!("{:.0} MB", value / 1e6)
    } else {
        format!("{:.0} KB", value / 1e3)
    }
}

// ---------------------------------------------------------------------------
// Detección
// ---------------------------------------------------------------------------

/// Palabras de un texto: minúsculas y partidas por cualquier no-alfanumérico.
fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

fn has_word(list: &[String], candidates: &[&str]) -> bool {
    list.iter().any(|word| candidates.contains(&word.as_str()))
}

fn has_any(text: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| text.contains(needle))
}

const CASTELLANO: &[&str] = &[
    "castellano", "castellana", "castell", "espanol", "español", "spanish", "spa", "esp",
];
const LATINO: &[&str] = &["latino", "latina", "lat", "latam", "latinoamerica", "latin"];
const DUAL: &[&str] = &["dual", "duala", "multi"];

const SPAIN_FLAGS: &[&str] = &["🇪🇸", "🇮🇨"];
const LATAM_FLAGS: &[&str] = &[
    "🇲🇽", "🇦🇷", "🇨🇱", "🇨🇴", "🇵🇪", "🇻🇪", "🇺🇾", "🇪🇨", "🇧🇴", "🇵🇾", "🇨🇺", "🇩🇴", "🇬🇹", "🇭🇳",
    "🇸🇻", "🇳🇮", "🇵🇦", "🇨🇷", "🇵🇷",
];

pub fn detect_tier(text: &str) -> Tier {
    let lower = text.to_lowercase();
    if has_word(&words(&lower), &["4k"]) || has_any(&lower, &["2160p", "uhd"]) {
        Tier::Uhd
    } else if lower.contains("1080p") || lower.contains("1080i") {
        Tier::P1080
    } else if lower.contains("720p") {
        Tier::P720
    } else {
        Tier::Sd
    }
}

pub fn detect_hdr(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let mut out = Vec::new();
    if has_any(&lower, &["dolby vision", "dovi", "do.vi"]) || has_word(&words(&lower), &["dv"]) {
        out.push("Dolby Vision".to_string());
    }
    let plus = has_any(&lower, &["hdr10+", "hdr10plus"]);
    if plus {
        out.push("HDR10+".to_string());
    }
    if !plus && has_any(&lower, &["hdr10", "hdr 10"]) {
        out.push("HDR10".to_string());
    } else if !plus && bare_hdr(&lower) {
        out.push("HDR10".to_string());
    }
    if lower.contains("hlg") {
        out.push("HLG".to_string());
    }
    out
}

/// "HDR" suelto (sin el `10`). Se descarta cuando forma parte de un tag con
/// guion (`HDR-Rhea`), que en la práctica es el nombre de un grupo: el nombre
/// `(HDR-Rhea-Open Matte)` no significa que la pista sea HDR10.
fn bare_hdr(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut cursor = 0;
    while let Some(found) = text[cursor..].find("hdr") {
        let index = cursor + found;
        let before_ok = index == 0 || !bytes[index - 1].is_ascii_alphanumeric();
        let rest = &text[index + 3..];
        let is_ten = rest.starts_with("10");
        let hyphen_word = rest.starts_with('-')
            && rest[1..].chars().next().map(char::is_alphabetic).unwrap_or(false);
        if before_ok && !is_ten && !hyphen_word {
            return true;
        }
        cursor = index + 3;
    }
    false
}

/// ¿El nombre declara la resolución de forma explícita?
///
/// Sin esta comprobación, un archivo sin `1080p`/`2160p` se etiquetaría como SD
/// aunque en realidad solo falte el dato (un remux de 84 GB, por ejemplo).
fn declares_resolution(text: &str) -> bool {
    let lower = text.to_lowercase();
    let list = words(&lower);
    has_word(&list, &["4k"]) || has_any(&lower, &["2160p", "1080p", "1080i", "720p", "576p", "540p", "480p"])
}

fn push_tag(out: &mut Vec<String>, label: String) {
    if !out.iter().any(|item| item == &label) {
        out.push(label);
    }
}

pub fn detect_audio(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let channels = if lower.contains("7.1") {
        Some("7.1")
    } else if lower.contains("5.1") {
        Some("5.1")
    } else if lower.contains("2.0") {
        Some("2.0")
    } else if lower.contains("5.0") {
        Some("5.0")
    } else {
        None
    };

    let mut out: Vec<String> = Vec::new();

    if lower.contains("atmos") {
        push_tag(
            &mut out,
            match channels {
                Some(ch) => format!("Dolby Atmos {ch}"),
                None => "Dolby Atmos".to_string(),
            },
        );
    }
    if lower.contains("truehd") || lower.contains("true hd") {
        push_tag(
            &mut out,
            match channels {
                Some(ch) => format!("Dolby TrueHD {ch}"),
                None => "Dolby TrueHD".to_string(),
            },
        );
    }
    if has_any(&lower, &["dts-hd ma", "dts-hd.ma", "dts hd ma", "dtshd ma", "dts-hd master"]) {
        push_tag(&mut out, "DTS-HD MA".to_string());
    } else if lower.contains("dts") {
        push_tag(&mut out, "DTS".to_string());
    }
    if has_any(&lower, &["dd+", "ddp", "eac3", "e-ac3", "dolby digital plus"]) {
        push_tag(
            &mut out,
            match channels {
                Some(ch) => format!("Dolby Digital+ {ch}"),
                None => "Dolby Digital+".to_string(),
            },
        );
    } else if has_any(&lower, &["dd 5.1", "dd5.1", "ac3 5.1", "ac3-5.1", "dolby digital 5.1"]) {
        push_tag(&mut out, "Dolby Digital 5.1".to_string());
    } else if has_any(&lower, &["dd 2.0", "dd2.0", "ac3 2.0", "dolby digital 2.0"]) {
        push_tag(&mut out, "Dolby Digital 2.0".to_string());
    } else if lower.contains("ac3") || lower.contains("dolby digital") {
        push_tag(
            &mut out,
            match channels {
                Some(ch) => format!("Dolby Digital {ch}"),
                None => "Dolby Digital".to_string(),
            },
        );
    }
    let had_audio = !out.is_empty();
    if lower.contains("flac") {
        push_tag(&mut out, "FLAC".to_string());
    } else if lower.contains("lpcm") || lower.contains("pcm") {
        push_tag(&mut out, "LPCM".to_string());
    } else if lower.contains("aac") && had_audio {
        push_tag(&mut out, "AAC".to_string());
    }
    out
}

fn spaced_lower(text: &str) -> String {
    let mut out = String::new();
    let mut space = true;
    for ch in text.to_lowercase().chars() {
        if ch.is_alphanumeric() {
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

/// Quita `spanish subs`, `multi-subs` y el resto de marcas que solo hablan de subtítulos.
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

fn filename_has_subs(filename: &str) -> bool {
    let lower = filename.to_lowercase();
    let spaced = format!(" {} ", spaced_lower(&lower));
    spaced.contains(" subs ")
        || spaced.contains(" sub ")
        || spaced.contains(" subtitles ")
        || spaced.contains(" subtitulado ")
        || spaced.contains(" multisubs ")
        || lower.contains("multi-subs")
        || lower.contains("sub.esp")
        || lower.contains("subesp")
}

/// Idioma del release. `hint` es la línea de banderas de audio de DMM (opcional).
///
/// El castellano de España gana a la pista latina. Un `es` suelto no cuenta, y
/// `spanish subs` / `multi-subs` no son doblaje ni audio dual.
pub fn detect_language(filename: &str, hint: &str, audio_codes: &[String]) -> Language {
    let filename_lower = filename.to_lowercase();
    let cleaned = strip_subtitle_phrases(filename);
    let list = words(&format!("{cleaned} {hint}"));
    let subs = filename_has_subs(filename);
    let spain_flag = SPAIN_FLAGS.iter().any(|flag| hint.contains(flag))
        || (SPAIN_FLAGS.iter().any(|flag| filename.contains(flag)) && !subs);
    let latam_flag = LATAM_FLAGS.iter().any(|flag| hint.contains(flag));
    let spa_code = audio_codes.iter().any(|code| code.eq_ignore_ascii_case("spa"));
    let es_es = filename_lower.contains("es-es")
        || filename_lower.contains("es_es")
        || filename_lower.contains("es.es");
    let castellano = spain_flag || es_es || has_word(&list, CASTELLANO);
    let latino = latam_flag || has_word(&list, LATINO);
    let dual = has_word(&list, DUAL);

    if castellano {
        return Language::Castellano;
    }
    if latino {
        return Language::Latino;
    }
    if dual {
        return Language::Dual;
    }
    if spa_code {
        return if audio_codes.len() > 1 {
            Language::Dual
        } else {
            Language::Castellano
        };
    }
    Language::Vo
}

/// Parser principal: nombre de archivo (y pista extra opcional) → `Release`.
///
/// `hint` admite la línea de audio de DMM ("TrueHD 7.1 • 🇬🇧 🇪🇸") o una cadena
/// vacía cuando solo conocemos el nombre del archivo.
pub fn parse(filename: &str, hint: &str, size_bytes: u64, audio_codes: &[String]) -> Release {
    let filename = filename.trim().to_string();
    let text = if hint.is_empty() {
        filename.clone()
    } else {
        format!("{filename} {hint}")
    };
    let tier = detect_tier(&text);
    let hdr = detect_hdr(&text);
    let audio = detect_audio(&text);
    let language = detect_language(&filename, hint, audio_codes);
    // `tier` sigue siendo SD para poder ordenar fuentes, pero si el nombre no
    // declara resolución no se muestra una etiqueta que no sabemos.
    let resolution = if declares_resolution(&text) { tier.label().to_string() } else { String::new() };

    Release {
        filename,
        size_bytes,
        size_label: human_size(size_bytes),
        tier,
        resolution,
        hdr,
        audio_label: if audio.is_empty() { "—".to_string() } else { audio.join(" · ") },
        audio,
        language,
        language_label: language.label().to_string(),
    }
}

/// Cuántos rasgos de release reconoce el nombre (para elegir el más descriptivo).
pub fn richness(name: &str) -> usize {
    let mut score = 0;
    if detect_tier(name) != Tier::Sd {
        score += 4;
    }
    score += detect_hdr(name).len() * 2;
    score += detect_audio(name).len() * 2;
    if detect_language(name, "", &[]) != Language::Vo {
        score += 2;
    }
    if is_video_name(name) {
        score += 3;
    }
    score
}

pub fn is_video_name(name: &str) -> bool {
    const VIDEO: &[&str] = &[
        "mkv", "mp4", "m4v", "avi", "ts", "m2ts", "mts", "webm", "mov", "wmv", "flv", "mpg", "mpeg",
    ];
    name.rsplit_once('.')
        .map(|(_, ext)| VIDEO.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// De varios nombres (archivo y carpetas del magnet) elige el más informativo.
pub fn richest_name<I: IntoIterator<Item = String>>(names: I) -> String {
    let mut best: Option<(usize, usize, String)> = None;
    for name in names {
        let name = name.trim().to_string();
        if name.is_empty() {
            continue;
        }
        let score = (richness(&name), name.len());
        let better = match &best {
            None => true,
            Some((best_score, best_len, _)) => score > (*best_score, *best_len),
        };
        if better {
            best = Some((score.0, score.1, name));
        }
    }
    best.map(|(_, _, name)| name).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsea_un_remux_4k_con_dv_hdr_y_atmos() {
        let release = parse(
            "Dune.2021.2160p.BluRay.REMUX.DV.P8.HDR.HEVC.Atmos.TrueHD.7.1-FGT.mkv",
            "",
            86_110_000_000,
            &[],
        );
        assert_eq!(release.tier, Tier::Uhd);
        assert_eq!(release.resolution, "2160p");
        assert!(release.hdr.iter().any(|tag| tag == "Dolby Vision"));
        assert!(release.hdr.iter().any(|tag| tag == "HDR10"));
        assert!(release.audio.iter().any(|tag| tag == "Dolby Atmos 7.1"));
        assert!(release.audio.iter().any(|tag| tag == "Dolby TrueHD 7.1"));
        assert_eq!(release.size_label, "86.11 GB");
    }

    #[test]
    fn detecta_castellano_latino_y_dual() {
        assert_eq!(detect_language("Peli.1080p.Castellano.mkv", "", &[]), Language::Castellano);
        assert_eq!(detect_language("Peli.1080p.Latino.mkv", "", &[]), Language::Latino);
        assert_eq!(detect_language("Peli.2020.MULTi.1080p.mkv", "", &[]), Language::Dual);
        assert_eq!(detect_language("Peli.2020.1080p.mkv", "", &[]), Language::Vo);
        assert_eq!(
            detect_language("Peli.2020.1080p.mkv", "", &["eng".into(), "spa".into()]),
            Language::Dual
        );
        assert_eq!(detect_language("Peli.2020.1080p.mkv", "", &["spa".into()]), Language::Castellano);
        assert_eq!(
            detect_language("Movie.2024.1080p.English.Spanish.Subs.mkv", "", &[]),
            Language::Vo
        );
        assert_eq!(
            detect_language("Series.S01E01.1080p.Multi-Subs.mkv", "", &[]),
            Language::Vo
        );
        assert_eq!(
            detect_language("Pelicula.2023.Dual.Castellano.Latino.mkv", "", &[]),
            Language::Castellano
        );
        assert_eq!(detect_language("Movie.ES.1080p.mkv", "", &[]), Language::Vo);
        assert_eq!(detect_language("Movie.ES-ES.1080p.mkv", "", &[]), Language::Castellano);
    }

    #[test]
    fn reconoce_hdr10_plus_dts_hd_ma_y_dd() {
        let release = parse(
            "Peli.2023.2160p.HDR10Plus.DTS-HD.MA.5.1.Castellano.mkv",
            "",
            20_000_000_000,
            &[],
        );
        assert!(release.hdr.iter().any(|tag| tag == "HDR10+"));
        assert!(release.audio.iter().any(|tag| tag == "DTS-HD MA"));
        assert_eq!(release.language_label, "Castellano");

        let dd = parse("Peli.1080p.AC3.5.1.mkv", "", 0, &[]);
        assert!(dd.audio.iter().any(|tag| tag == "Dolby Digital 5.1"));
        assert_eq!(dd.size_label, "—");
    }

    #[test]
    fn la_calidad_cae_a_sd_sin_resolucion() {
        assert_eq!(detect_tier("Peli.DVDRip.XviD.avi"), Tier::Sd);
        assert_eq!(detect_tier("Peli.720p.mkv"), Tier::P720);
        assert_eq!(detect_tier("Peli.1080p.mkv"), Tier::P1080);
        assert_eq!(detect_tier("Peli.4K.mkv"), Tier::Uhd);
    }

    #[test]
    fn elige_el_nombre_mas_descriptivo() {
        let names = vec![
            "predator.1987.4k-kc.mkv".to_string(),
            "Predator.1987.UNCUT.UHD.2160p.REMUX.HDR10.DV.TrueHD.5.1".to_string(),
            "Screens".to_string(),
        ];
        let best = richest_name(names);
        assert!(best.contains("UNCUT"), "{best}");
    }

    #[test]
    fn resume_los_rasgos_para_los_avisos() {
        let release = parse("Peli.2160p.DV.Atmos.7.1.Castellano.mkv", "", 1_500_000_000, &[]);
        let summary = release.summary();
        assert!(summary.starts_with("2160p · Dolby Vision"));
        assert!(summary.ends_with("Castellano"), "{summary}");
    }

    #[test]
    fn el_tamano_usa_unidades_decimales() {
        assert_eq!(human_size(86_410_000_000), "86.41 GB");
        assert_eq!(human_size(1_500_000_000_000), "1.50 TB");
        assert_eq!(human_size(700_000_000), "700 MB");
        assert_eq!(human_size(0), "—");
    }

    #[test]
    fn el_tag_de_grupo_hdr_rhea_no_marca_hdr10() {
        // Nombre real de un enlace de 1fichier: "(HDR-Rhea-Open Matte)".
        let release = parse("Matrix Reloaded (2003)(HDR-Rhea-Open Matte).mkv", "", 84_621_692_739, &[]);
        assert!(release.hdr.is_empty(), "{:?}", release.hdr);
        // Sin resolución en el nombre no inventamos una etiqueta.
        assert_eq!(release.resolution, "");
        assert_eq!(release.size_label, "84.62 GB");
        // Sin idioma declarado no se etiqueta como VO: no hay dato.
        assert_eq!(release.summary(), "");

        // Pero ".HDR." o "HDR10" sí cuentan.
        assert_eq!(detect_hdr("Peli.2021.2160p.HDR.mkv"), vec!["HDR10"]);
        assert_eq!(detect_hdr("Peli.2021.2160p.HDR10.mkv"), vec!["HDR10"]);
        assert_eq!(detect_hdr("Peli.2021.2160p.HDR10Plus.mkv"), vec!["HDR10+"]);
    }
}

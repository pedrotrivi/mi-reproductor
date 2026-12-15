export function formatTime(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) return "0:00";
  const total = Math.floor(seconds);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const ss = String(s).padStart(2, "0");
  if (h > 0) return `${h}:${String(m).padStart(2, "0")}:${ss}`;
  return `${m}:${ss}`;
}

/** Tiempo restante con signo: "-11:30". */
export function formatRemaining(timePos: number, duration: number): string {
  const rest = Math.max(0, duration - timePos);
  return `-${formatTime(rest)}`;
}

export function qualityLabel(height: number, gamma: string): string | null {
  if (!height || height <= 0) return null;
  const base =
    height >= 2000 ? "2160p" : height >= 1400 ? "1440p" : height >= 1000 ? "1080p" : height >= 700 ? "720p" : `${height}p`;
  const hdr = /pq|hlg/i.test(gamma);
  return hdr ? `${base} HDR` : base;
}

export function isHdr(gamma: string): boolean {
  return /pq|hlg/i.test(gamma);
}

export function codecLabel(codec: string): string {
  const name = (codec || "").toLowerCase();
  if (!name) return "—";
  if (name.includes("truehd")) return "TrueHD";
  if (name.includes("dts-hd") || name.includes("dts_hd")) return "DTS-HD MA";
  if (name.includes("dts")) return "DTS";
  if (name.includes("eac3") || name.includes("ec-3")) return "EAC3";
  if (name.includes("ac3") || name.includes("ac-3")) return "AC3";
  if (name.includes("flac")) return "FLAC";
  if (name.includes("opus")) return "Opus";
  if (name.includes("aac")) return "AAC";
  if (name.includes("mp3")) return "MP3";
  if (name.includes("ass") || name.includes("ssa")) return "ASS";
  if (name.includes("pgs") || name.includes("hdmv")) return "PGS";
  if (name.includes("subrip") || name === "srt") return "SRT";
  if (name.includes("webvtt") || name === "vtt") return "VTT";
  if (name.includes("mov_text") || name.includes("text")) return "TXT";
  return codec;
}

const LANGS: Record<string, string> = {
  es: "ES",
  spa: "ES",
  en: "EN",
  eng: "EN",
  ja: "JA",
  jpn: "JA",
  fr: "FR",
  fre: "FR",
  de: "DE",
  ger: "DE",
  it: "IT",
  pt: "PT",
  ru: "RU",
  ko: "KO",
  zh: "ZH",
  ar: "AR",
  und: "UND",
};

export function langLabel(lang: string): string {
  if (!lang) return "";
  const key = lang.toLowerCase().slice(0, 3);
  return LANGS[key] ?? lang.toUpperCase().slice(0, 3);
}

const LANG_NAMES: Record<string, string> = {
  spa: "Español",
  es: "Español",
  eng: "Inglés",
  en: "Inglés",
  jpn: "Japonés",
  ja: "Japonés",
  fre: "Francés",
  fra: "Francés",
  fr: "Francés",
  ger: "Alemán",
  deu: "Alemán",
  de: "Alemán",
  ita: "Italiano",
  it: "Italiano",
  por: "Portugués",
  pt: "Portugués",
  rus: "Ruso",
  ru: "Ruso",
  kor: "Coreano",
  ko: "Coreano",
  chi: "Chino",
  zho: "Chino",
  zh: "Chino",
  ara: "Árabe",
  ar: "Árabe",
  nld: "Neerlandés",
  dut: "Neerlandés",
  pol: "Polaco",
  pl: "Polaco",
  tur: "Turco",
  tr: "Turco",
  swe: "Sueco",
  sv: "Sueco",
  nor: "Noruego",
  no: "Noruego",
  dan: "Danés",
  da: "Danés",
  fin: "Finés",
  fi: "Finés",
  ces: "Checo",
  cze: "Checo",
  cs: "Checo",
  hun: "Húngaro",
  hu: "Húngaro",
  ell: "Griego",
  gre: "Griego",
  el: "Griego",
  heb: "Hebreo",
  he: "Hebreo",
  hin: "Hindi",
  hi: "Hindi",
  tha: "Tailandés",
  th: "Tailandés",
  ukr: "Ucraniano",
  uk: "Ucraniano",
  und: "Desconocido",
};

export function langName(lang: string): string {
  if (!lang) return "";
  const key = lang.toLowerCase().replace("_", "-");
  return LANG_NAMES[key.slice(0, 2)] ?? LANG_NAMES[key.slice(0, 3)] ?? "";
}

/**
 * El campo `title` de muchos MKV trae el nombre del release group
 * ("LatinoMegaHD"), que no aporta nada. Solo lo mostramos si dice algo útil.
 */
const NOTE_KEYWORDS = [
  "castellano",
  "latino",
  "latam",
  "españa",
  "spain",
  "forzado",
  "forced",
  "completo",
  "complet",
  "comentario",
  "commentary",
  "director",
  "doblaje",
  "original",
  "vose",
  "vos",
  "dual",
  "sdh",
  "signos",
  "karaoke",
  "lyrics",
];

export function trackNote(title: string): string | null {
  const raw = (title || "").trim();
  if (!raw) return null;
  const low = raw.toLowerCase();
  const useful = NOTE_KEYWORDS.some((keyword) => low.includes(keyword));
  if (!useful) return null;
  const cleaned = raw.replace(/[[\]{}]/g, "").replace(/\s{2,}/g, " ").trim();
  return cleaned || null;
}

/** "Español (Castellano)", "Inglés", … */
export function trackName(track: { id: number; lang: string; title: string }): string {
  const language = langName(track.lang);
  const note = trackNote(track.title);
  if (language && note) return `${language} (${note})`;
  if (language) return language;
  if (note) return note;
  return `Pista ${track.id}`;
}

/** Metadatos secundarios de la pista: canales y flags. */
export function trackDetail(track: {
  kind: string;
  channels: number;
  forced: boolean;
  isDefault: boolean;
}): string[] {
  const parts: string[] = [];
  if (track.kind === "audio") {
    const channels = channelLabel(track.channels);
    if (channels) parts.push(channels);
  }
  if (track.forced) parts.push("Forzados");
  if (track.isDefault) parts.push("Default");
  return parts;
}

/** 6 -> "5.1", 8 -> "7.1", 2 -> "2.0". */
export function channelLabel(count: number | string): string {
  const n = typeof count === "number" ? count : Number.parseInt(count, 10);
  if (!Number.isFinite(n) || n <= 0) return "";
  if (n === 1) return "Mono";
  if (n === 2) return "2.0";
  if (n === 6) return "5.1";
  if (n === 7) return "6.1";
  if (n === 8) return "7.1";
  return `${n}.0`;
}

export function audioBadge(lang: string, codec: string, channels: string): string {
  return [langLabel(lang), codecLabel(codec), channelLabel(channels)].filter(Boolean).join(" · ");
}

/** Convierte "Dragon.Ball.Z.S01E04.1080p.mkv" en algo legible. */
export function prettyTitle(filename: string): string {
  if (!filename) return "";
  const noExt = filename.replace(/\.[a-z0-9]{2,4}$/i, "");
  return noExt.replace(/[._]+/g, " ").replace(/\s{2,}/g, " ").trim();
}

/** mpv reporta el endpoint del proxy ("video"), que no es un título útil. */
const PROXY_STUB = /^(video|stream|media|play)$/i;

/** Nombre decente a partir del origen cuando mpv no aporta uno real. */
export function nameFromSource(source: string): string {
  if (!source) return "";
  if (source.toLowerCase().startsWith("magnet:")) {
    const match = /[?&]dn=([^&]+)/i.exec(source);
    if (match) {
      try {
        return decodeURIComponent(match[1].replace(/\+/g, " "));
      } catch {
        return match[1];
      }
    }
    return "";
  }
  const path = source.split(/[?#]/)[0];
  const last = path.split("/").filter(Boolean).pop() ?? "";
  if (!last) return "";
  // Un host no es un título: "https://1fichier.com/?abc" no debe mostrarse
  // como si fuera el nombre del vídeo. Los ficheros (aunque acaben en .mp4)
  // sí se conservan.
  try {
    if (last.toLowerCase() === new URL(source).host.toLowerCase()) return "";
  } catch {
    /* no es una URL absoluta: el último segmento sirve tal cual */
  }
  try {
    return decodeURIComponent(last);
  } catch {
    return last;
  }
}

/** Título definitivo para la barra superior. */
export function displayTitle(mediaTitle: string, filename: string, source: string): string {
  const candidates = [mediaTitle, filename];
  for (const candidate of candidates) {
    const name = (candidate || "").trim();
    if (name && !PROXY_STUB.test(name.replace(/\.[a-z0-9]{2,4}$/i, ""))) {
      return name;
    }
  }
  return nameFromSource(source);
}

/** Extrae un subtítulo técnico del nombre del fichero (calidad, fuente, códec). */
export function techSubtitle(filename: string): string {
  if (!filename) return "";
  const cleaned = filename.replace(/\.[a-z0-9]{2,4}$/i, "");
  const pattern =
    /(2160p|1080p|720p|480p|4k|uhd|remux|blu-?ray|bdrip|web-?dl|webrip|hdtv|hdr10\+?|hdr|dolby\s?vision|dv|hevc|h\.?265|x265|av1|x264|h\.?264|10\s?bit|8\s?bit|proper|repack|extended|director'?s?\s?cut|imax)/gi;
  const found = cleaned.match(pattern) ?? [];
  const unique: string[] = [];
  for (const token of found) {
    const normalized = token.replace(/\s+/g, "").toUpperCase();
    if (!unique.some((item) => item.toUpperCase() === normalized)) {
      unique.push(token.trim());
    }
  }
  return unique.join(" · ");
}

/** 142 -> "2 h 22 min". */
export function formatRuntime(minutes?: number): string {
  if (!minutes || !Number.isFinite(minutes) || minutes <= 0) return "";
  const h = Math.floor(minutes / 60);
  const m = Math.round(minutes % 60);
  if (h <= 0) return `${m} min`;
  return `${h} h ${String(m).padStart(2, "0")} min`;
}


/**
 * Modo Ahorro de Datos: límite de resolución y escalera de calidad.
 *
 * Los enlaces de TorBox/AllDebrid apuntan al archivo original, así que la única
 * forma de gastar menos datos es elegir un release más pequeño. Este módulo
 * decide qué resoluciones entran bajo el límite, qué candidato es el mejor
 * dentro de él (prefiriendo encodes ligeros HEVC/x265/MicroHD frente a remux) y
 * qué opciones ofrece el menú de calidad del OSD.
 */

import type { CatalogSource } from "../data/catalogSources";
import type { SourceCandidate } from "../services/discover";
import { qualityBucket, type QualityBucket } from "./sourceQuota";

export type PlaybackQualityCap = "auto" | "1080p" | "720p";

/** Valores admitidos por `settings.player.maxPlaybackQuality`. */
export const PLAYBACK_QUALITY_CAPS: readonly PlaybackQualityCap[] = ["auto", "1080p", "720p"];

export const QUALITY_CAP_LABEL: Record<PlaybackQualityCap, string> = {
  auto: "Auto",
  "1080p": "1080p",
  "720p": "720p",
};

/** Opciones del selector de Ajustes → Reproducción. */
export const PLAYBACK_QUALITY_OPTIONS: Array<{ id: PlaybackQualityCap; label: string; hint: string }> = [
  { id: "auto", label: "Auto", hint: "La mejor disponible" },
  { id: "1080p", label: "1080p", hint: "Equilibrio" },
  { id: "720p", label: "720p", hint: "Máximo ahorro" },
];

export const QUALITY_BUCKET_LABEL: Record<QualityBucket, string> = {
  "2160p": "4K",
  "1080p": "1080p",
  "720p": "720p",
  SD: "SD",
};

/** Orden de mejor a peor. `SD` también entra en el modo ahorro. */
export const QUALITY_BUCKET_ORDER: readonly QualityBucket[] = ["2160p", "1080p", "720p", "SD"];

const BUCKET_RANK: Record<QualityBucket, number> = {
  "2160p": 4,
  "1080p": 3,
  "720p": 2,
  SD: 1,
};

export function bucketRank(quality: string): number {
  return BUCKET_RANK[qualityBucket(quality)];
}

/** `true` si esa resolución cabe en el límite (`auto` = todas). */
export function fitsCap(quality: string, cap: PlaybackQualityCap): boolean {
  if (cap === "auto") return true;
  return bucketRank(quality) <= BUCKET_RANK[cap];
}

/** Resoluciones permitidas, de mejor a peor. */
export function bucketsUnderCap(cap: PlaybackQualityCap): QualityBucket[] {
  if (cap === "auto") return [...QUALITY_BUCKET_ORDER];
  const max = BUCKET_RANK[cap];
  return QUALITY_BUCKET_ORDER.filter((bucket) => BUCKET_RANK[bucket] <= max);
}

// ---------------------------------------------------------------------------
// Red: datos móviles y Ahorro de datos del sistema
// ---------------------------------------------------------------------------

interface NetworkInformationLike {
  type?: string;
  effectiveType?: string;
  saveData?: boolean;
}

function connectionInfo(): NetworkInformationLike | null {
  if (typeof navigator === "undefined") return null;
  const nav = navigator as Navigator & { connection?: NetworkInformationLike };
  return nav.connection ?? null;
}

/**
 * ¿La conexión es de datos móviles?
 *
 * Chrome/Android publica `type`; en los builds donde falta se mira
 * `effectiveType`, porque un 2G/3G efectivo es el mismo problema.
 */
export function isCellularConnection(): boolean {
  const info = connectionInfo();
  if (!info) return false;
  if (info.type === "cellular") return true;
  return info.effectiveType === "slow-2g" || info.effectiveType === "2g" || info.effectiveType === "3g";
}

/** Ahorro de datos activado en el sistema (Android/Chrome). */
export function isSaveDataEnabled(): boolean {
  return connectionInfo()?.saveData === true;
}

export interface PlayerNetworkPrefs {
  maxPlaybackQuality?: PlaybackQualityCap;
  /** Móvil: `auto` baja solo cuando la conexión es de datos móviles. */
  autoLowerOnCellular?: boolean;
}

/**
 * Límite que se aplica de verdad.
 *
 * Un límite explícito manda siempre. Con `auto`, si el usuario pidió bajar en
 * datos móviles: el Ahorro de datos del sistema deja 720p y una conexión móvil
 * normal 1080p.
 */
export function effectiveQualityCap(prefs: PlayerNetworkPrefs): PlaybackQualityCap {
  const chosen = prefs.maxPlaybackQuality ?? "auto";
  if (chosen !== "auto") return chosen;
  if (!prefs.autoLowerOnCellular) return "auto";
  if (isSaveDataEnabled()) return "720p";
  if (isCellularConnection()) return "1080p";
  return "auto";
}

/** Texto corto para explicar por qué se está ahorrando. */
export function dataSaverReason(prefs: PlayerNetworkPrefs): string | null {
  const chosen = prefs.maxPlaybackQuality ?? "auto";
  if (chosen !== "auto") return `Calidad máxima ${chosen}`;
  if (!prefs.autoLowerOnCellular) return null;
  if (isSaveDataEnabled()) return "Ahorro de datos del sistema";
  if (isCellularConnection()) return "Conectado por datos móviles";
  return null;
}

/** ¿Hay que recortar el búfer de red? (`auto` sin datos móviles = no). */
export function dataSaverActive(prefs: PlayerNetworkPrefs): boolean {
  return effectiveQualityCap(prefs) !== "auto";
}

// ---------------------------------------------------------------------------
// Peso del encode: ligeros primero
// ---------------------------------------------------------------------------

const HEAVY_PATTERNS = [/remux/i, /bdremux/i, /full\s*bd/i, /truehd/i, /dts-hd/i, /dts-x/i, /atmos/i];
const LIGHT_PATTERNS = [/\bhevc\b/i, /h\.?265/i, /\bx265\b/i, /micro\s?hd/i, /\bav1\b/i, /10\s?bit/i];

/**
 * Peso relativo del release: negativo (ligero) para HEVC/x265/MicroHD, positivo
 * (pesado) para remux y audios sin pérdida. Se usa como criterio secundario.
 */
export function encodeWeight(text: string): number {
  let weight = 0;
  for (const pattern of HEAVY_PATTERNS) if (pattern.test(text)) weight += 2;
  for (const pattern of LIGHT_PATTERNS) if (pattern.test(text)) weight -= 1;
  return weight;
}

// ---------------------------------------------------------------------------
// Alternativas por resolución (menú de calidad del OSD)
// ---------------------------------------------------------------------------

export interface QualityChoice {
  bucket: QualityBucket;
  /** Etiqueta corta: `4K`, `1080p`, `720p`, `SD`. */
  label: string;
  /** Tamaño legible: `24.5 GB`. */
  size: string;
  sizeBytes: number;
  /** Nombre del release, para el `title` del botón. */
  detail: string;
  origin: "catalog" | "remote";
  /** Fuente del catálogo (`origin === "catalog"`). */
  source?: CatalogSource;
  /** Candidato de discover (`origin === "remote"`). */
  candidate?: SourceCandidate;
}

const isCastellano = (audio: string): boolean => {
  const text = audio.toLowerCase();
  return text.includes("castellano") || text.includes("español") || text.includes("espanol") || text === "es" || text === "multi";
};

const episodeMatches = (
  source: { season?: number; episode?: number },
  season?: number,
  episode?: number,
): boolean => {
  if (!season || !episode) return true;
  if (!source.season || !source.episode) return true; // packs: sirven para cualquier capítulo
  return source.season === season && source.episode === episode;
};

const sizeBytesOf = (value: string): number => {
  const match = /([\d.,]+)\s*(TB|GB|MB)/i.exec(value);
  if (!match) return 0;
  const number = Number.parseFloat(match[1].replace(",", "."));
  if (!Number.isFinite(number)) return 0;
  const unit = match[2].toUpperCase();
  const factor = unit === "TB" ? 1024 ** 4 : unit === "GB" ? 1024 ** 3 : 1024 ** 2;
  return number * factor;
};

/** Mejor fuente del catálogo dentro de una resolución (ligera primero). */
function bestCatalogInBucket(
  catalog: CatalogSource[],
  bucket: QualityBucket,
  season?: number,
  episode?: number,
): CatalogSource | null {
  const options = catalog.filter(
    (source) =>
      !source.uri.startsWith("demo:") &&
      isCastellano(source.audio) &&
      qualityBucket(source.quality) === bucket &&
      episodeMatches(source, season, episode),
  );
  if (options.length === 0) return null;
  return [...options].sort(
    (a, b) =>
      encodeWeight(a.label) - encodeWeight(b.label) ||
      sizeBytesOf(a.size) - sizeBytesOf(b.size),
  )[0];
}

/** Mejor candidato de discover dentro de una resolución (cacheado y ligero). */
function bestRemoteInBucket(
  candidates: SourceCandidate[],
  bucket: QualityBucket,
): SourceCandidate | null {
  const options = candidates.filter(
    (candidate) =>
      (candidate.audio === "ES" || candidate.audio === "MULTI") &&
      qualityBucket(candidate.quality) === bucket,
  );
  if (options.length === 0) return null;
  return [...options].sort(
    (a, b) =>
      Number(b.cached) - Number(a.cached) ||
      encodeWeight(a.title) - encodeWeight(b.title) ||
      a.sizeBytes - b.sizeBytes,
  )[0];
}

/**
 * Una opción por resolución disponible.
 *
 * Cuando el catálogo y discover ofrecen la misma resolución se queda el más
 * ligero: en modo ahorro, un 2160p de 24 GB gana a un remux de 62 GB.
 */
export function qualityAlternatives(input: {
  catalog: CatalogSource[];
  candidates: SourceCandidate[];
  season?: number;
  episode?: number;
}): QualityChoice[] {
  const choices: QualityChoice[] = [];
  for (const bucket of QUALITY_BUCKET_ORDER) {
    const fromCatalog = bestCatalogInBucket(input.catalog, bucket, input.season, input.episode);
    const fromRemote = bestRemoteInBucket(input.candidates, bucket);
    const catalogBytes = fromCatalog ? sizeBytesOf(fromCatalog.size) : Number.POSITIVE_INFINITY;
    const remoteBytes = fromRemote ? fromRemote.sizeBytes : Number.POSITIVE_INFINITY;
    // Empate o catálogo más pequeño: manda el catálogo (es determinista).
    const preferCatalog = fromCatalog !== null && catalogBytes <= remoteBytes;
    if (preferCatalog && fromCatalog) {
      choices.push({
        bucket,
        label: QUALITY_BUCKET_LABEL[bucket],
        size: fromCatalog.size,
        sizeBytes: sizeBytesOf(fromCatalog.size),
        detail: fromCatalog.label,
        origin: "catalog",
        source: fromCatalog,
      });
    } else if (fromRemote) {
      choices.push({
        bucket,
        label: QUALITY_BUCKET_LABEL[bucket],
        size: fromRemote.size,
        sizeBytes: fromRemote.sizeBytes,
        detail: fromRemote.title,
        origin: "remote",
        candidate: fromRemote,
      });
    }
  }
  return choices;
}

/** Resolución del vídeo en curso (ficha del catálogo o alto real de mpv). */
export function currentQualityBucket(quality: string | null | undefined, videoHeight: number): QualityBucket {
  if (quality) return qualityBucket(quality);
  if (videoHeight >= 2000) return "2160p";
  if (videoHeight >= 1000) return "1080p";
  if (videoHeight >= 700) return "720p";
  return "SD";
}

/**
 * Identidad del episodio en curso para las alternativas.
 *
 * Evita que el menú de calidad pinte las resoluciones del título anterior.
 */
export function qualityKey(itemKey: string, season?: number, episode?: number): string {
  return `${itemKey}|${season ?? ""}|${episode ?? ""}`;
}

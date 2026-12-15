/**
 * Buscar fuentes por título y resolverlas con TorBox.
 *
 * Todo ocurre en Rust (`discover_sources` y `resolve_source`): las claves de
 * TMDB y TorBox salen del Credential Manager y nunca llegan al webview.
 *
 * Cadena: TMDB (título → IMDb) → Torrentio (hashes) → TorBox `checkcached`.
 * `discoverSources` no toca la cuenta: solo dice qué hay y qué está en caché.
 * `resolveSource` es lo único que añade el torrent (y con `onlyCached` solo si
 * ya estaba descargado en TorBox, así que no gasta slot).
 */

import { invoke } from "@tauri-apps/api/core";
import { tauriAvailable } from "../lib/tauri";
import type { ResolvedRelease } from "./debrid";

export interface DiscoverOptions {
  /** Título a buscar ("Los Vengadores"). */
  query: string;
  /** Año de estreno: desempata los títulos homónimos de TMDB. */
  year?: number;
  kind?: "auto" | "movie" | "tv";
  season?: number;
  episode?: number;
  /** Idioma preferido del audio; ordena, no filtra. */
  audio?: "any" | "castellano" | "latino" | "vo";
  minSeeders?: number;
  maxGb?: number;
  /** Cuántos candidatos devolver (por defecto 12). */
  limit?: number;
  /** Ignora la caché en disco del backend y vuelve a consultar los addons. */
  forceRefresh?: boolean;
}

export interface DiscoveredTitle {
  tmdbId: number;
  imdbId: string;
  kind: "movie" | "tv";
  name: string;
  year: string;
}

export interface SourceCandidate {
  infoHash: string;
  title: string;
  /** "2160p", "1080p", "720p" o "SD". */
  quality: string;
  /** "ES", "LAT", "MULTI" o "VO". */
  audio: string;
  seeders: number;
  size: string;
  sizeBytes: number;
  tracker: string;
  /** Ya está en la caché de TorBox: se reproduce al instante. */
  cached: boolean;
  /** El release es ese episodio concreto (no un pack). */
  episodeMatch: boolean;
  /** Pack de temporada completa, no un capítulo suelto. */
  isPack?: boolean;
  /** Coincide con el `audio` pedido. */
  audioMatch: boolean;
  /** Addon de origen: `TORRENTIO-ES`, `TORRENTIO`, `PEERFLIX` o `MEDIAFUSION`. */
  origin?: string;
  /** URL directa de MediaFusion (`/playback/...`) cuando no hay infoHash. */
  directUrl?: string;
  /** `torrent`, `usenet` o `direct`. */
  sourceType?: string;
  /** `TORBOX`, `ALLDEBRID`, `DIRECT` o vacío. */
  debrid?: string;
  /** Enlace NZB cuando `sourceType` es `usenet`. */
  nzbUrl?: string;
}

export interface DiscoverReport {
  title: DiscoveredTitle;
  /** Otras coincidencias de TMDB, por si el usuario buscaba otra. */
  alternatives: DiscoveredTitle[];
  /** Ya ordenados: cacheado, episodio, idioma, calidad y seeders. */
  candidates: SourceCandidate[];
  cached: number;
  audio: string;
}

export interface ResolvedSource {
  provider: string;
  url: string;
  filename: string;
  sizeBytes: number;
  sizeLabel: string;
  summary: string;
  release: ResolvedRelease;
}

const needsApp = (): void => {
  if (!tauriAvailable()) {
    throw new Error("Buscar fuentes solo está disponible dentro de la app");
  }
};

/** Preferencia de audio de la app según los idiomas de `settings.player`. */
export function audioPreferenceOf(langs: string | undefined): "castellano" | "latino" | "vo" | "any" {
  const text = (langs ?? "").toLowerCase();
  if (!text.trim()) return "castellano";
  if (text.includes("castellano") || text.includes("es-es") || /\bspa\b/.test(text)) return "castellano";
  if (text.includes("latino") || text.includes("es-419") || text.includes("latam")) return "latino";
  if (/\beng?\b|\ben-us\b/.test(text)) return "vo";
  return "any";
}

/**
 * Último informe por combinación de búsqueda.
 *
 * Reabrir la ficha (o volver de otra pestaña) no debe repetir tres llamadas a
 * la red: Torrentio tarda segundos y la caché de TorBox cambia poco. Se
 * descarta a los 10 minutos o al pulsar «actualizar».
 */
const REPORT_TTL = 10 * 60 * 1000;
const reportCache = new Map<string, { at: number; report: DiscoverReport }>();

const cacheKey = (options: DiscoverOptions): string =>
  JSON.stringify([
    options.query.trim().toLowerCase(),
    options.year ?? null,
    options.kind ?? "auto",
    options.season ?? null,
    options.episode ?? null,
    options.audio ?? "any",
    options.minSeeders ?? 0,
    options.maxGb ?? null,
    options.limit ?? null,
  ]);

/** Olvida lo cacheado (el botón «actualizar» del panel). */
export function clearDiscoverCache(): void {
  reportCache.clear();
}

/** Candidatos para un título, con la caché de TorBox ya marcada. */
export async function discoverSources(
  options: DiscoverOptions,
  refresh = false,
): Promise<DiscoverReport> {
  needsApp();
  const key = cacheKey(options);
  if (!refresh) {
    const hit = reportCache.get(key);
    if (hit && Date.now() - hit.at < REPORT_TTL) return hit.report;
  }
  const report = await invoke<DiscoverReport>("discover_sources", {
    options: { ...options, forceRefresh: refresh },
  });
  reportCache.set(key, { at: Date.now(), report });
  return report;
}

/**
 * Convierte un candidato en un enlace reproducible.
 *
 * `onlyCached` (por defecto `true`) exige que TorBox ya lo tenga: si no, no se
 * añade nada a la cuenta. Ponlo en `false` para aceptar una descarga nueva.
 */
export async function resolveSource(
  infoHash: string,
  onlyCached = true,
  target?: { season?: number; episode?: number; sourceType?: string; nzbUrl?: string },
): Promise<ResolvedSource> {
  needsApp();
  return invoke<ResolvedSource>("resolve_source", {
    infoHash,
    onlyCached,
    season: target?.season ?? null,
    episode: target?.episode ?? null,
    sourceType: target?.sourceType ?? null,
    nzbUrl: target?.nzbUrl ?? null,
  });
}

export interface QueuedSource {
  provider: string;
  status: string;
  id: number;
  label: string;
}

/** Manda un torrent o NZB sin caché a TorBox o AllDebrid, sin esperar a que termine. */
export async function queueUncachedSource(candidate: Pick<SourceCandidate, "infoHash" | "sourceType" | "nzbUrl">): Promise<QueuedSource> {
  needsApp();
  return invoke<QueuedSource>("queue_uncached_source", {
    infoHash: candidate.infoHash,
    sourceType: candidate.sourceType ?? "torrent",
    nzbUrl: candidate.nzbUrl ?? null,
  });
}

/** Caché corta de `mylist`: añadir un torrent a mano debe verse enseguida. */
const ACCOUNT_HASHES_TTL = 60 * 1000;
let accountCache: { at: number; hashes: string[] } | null = null;

/**
 * Hashes que el usuario ya tiene en su cuenta de TorBox (`torrents/mylist`).
 *
 * El panel los excluye de `discoverSources` antes de aplicar el cupo. Si
 * TorBox falla se devuelve `[]` (el backend ya lo hace): quedarse sin la lista
 * de la cuenta no debe impedir ver fuentes. `refresh` salta la caché.
 */
export async function listAccountHashes(refresh = false): Promise<string[]> {
  if (!tauriAvailable()) return [];
  if (!refresh && accountCache && Date.now() - accountCache.at < ACCOUNT_HASHES_TTL) {
    return accountCache.hashes;
  }
  try {
    const hashes = await invoke<string[]>("torbox_account_hashes");
    accountCache = { at: Date.now(), hashes };
    return hashes;
  } catch {
    return [];
  }
}

/** Olvida la caché de `mylist` (tras resolver o añadir un torrent). */
export function clearAccountHashesCache(): void {
  accountCache = null;
}

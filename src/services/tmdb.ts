/**
 * Cliente de TMDB (es-ES) con datos de ejemplo como red de seguridad.
 *
 * La key se lee del `.env` de la raíz del repo (`VITE_TMDB_API_KEY` o el
 * `TMDB_API_KEY` que ya existía). Acepta tanto el token v4 (JWT, va en la
 * cabecera Authorization) como la key v3 de 32 caracteres (va en la query).
 */

import { invoke } from "@tauri-apps/api/core";
import { titleIncludes } from "../data/catalogSources";
import { tauriAvailable } from "../lib/tauri";

export type MediaKind = "movie" | "tv" | "collection";

export interface CatalogItem {
  /** Clave estable en React: "movie-603", "collection-10". */
  key: string;
  tmdbId: number;
  kind: MediaKind;
  title: string;
  overview: string;
  poster: string | null;
  backdrop: string | null;
  year: string;
  rating: number;
  /** Minutos, cuando la ficha los conoce. */
  runtime?: number;
  /** Películas que forman una saga. */
  parts?: CatalogItem[];
}

export interface CatalogRow {
  key: string;
  title: string;
  subtitle?: string;
  items: CatalogItem[];
}

const IMAGE = "https://image.tmdb.org/t/p";

/**
 * En la app, la key vive en el Credential Manager de Windows y las peticiones
 * pasan por Rust (`tmdb_request`): el webview nunca ve el valor ni el bundle
 * contiene ninguna clave. Este flag lo mantiene el `settingsStore`.
 */
let tmdbReady = false;

export function setTmdbConfigured(value: boolean): void {
  tmdbReady = value;
}

export function isTmdbConfigured(): boolean {
  return tmdbReady;
}

export const posterUrl = (path: string | null, size = "w500"): string | null =>
  path ? `${IMAGE}/${size}${path}` : null;

export const backdropUrl = (path: string | null, size = "w1280"): string | null =>
  path ? `${IMAGE}/${size}${path}` : null;

// ---------------------------------------------------------------------------
// Transporte
// ---------------------------------------------------------------------------

const cache = new Map<string, CatalogItem[]>();
/** Episodios ya pedidos a TMDB (`tmdbId:season`). */
const seasonCache = new Map<string, EpisodeInfo[]>();
/** Temporadas publicadas por TMDB (`tmdbId`). */
const seasonListCache = new Map<number, SeasonSummary[]>();

export function clearTmdbCache(): void {
  cache.clear();
  seasonCache.clear();
  seasonListCache.clear();
  recommendationsCache.clear();
}

function cleanParams(
  params: Record<string, string | number | undefined>,
): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [name, value] of Object.entries(params)) {
    if (value !== undefined && value !== "") out[name] = String(value);
  }
  return out;
}

async function request<T>(
  path: string,
  params: Record<string, string | number | undefined> = {},
): Promise<T> {
  if (!tauriAvailable()) {
    throw new Error("TMDB solo está disponible dentro de la app de escritorio");
  }
  return invoke<T>("tmdb_request", { path, params: cleanParams(params) });
}

interface RawTitle {
  id?: number;
  title?: string;
  name?: string;
  overview?: string;
  poster_path?: string | null;
  backdrop_path?: string | null;
  vote_average?: number;
  release_date?: string;
  first_air_date?: string;
  media_type?: string;
  runtime?: number;
}

const yearOf = (raw: RawTitle): string => {
  const date = raw.release_date || raw.first_air_date || "";
  return date.slice(0, 4);
};

function toItem(raw: RawTitle, kind: MediaKind): CatalogItem | null {
  if (!raw.id || !Number.isFinite(raw.id)) return null;
  const title = (raw.title || raw.name || "").trim();
  if (!title) return null;
  return {
    key: `${kind}-${raw.id}`,
    tmdbId: raw.id,
    kind,
    title,
    overview: (raw.overview || "").trim(),
    poster: posterUrl(raw.poster_path ?? null),
    backdrop: backdropUrl(raw.backdrop_path ?? null),
    year: yearOf(raw),
    rating: Number(raw.vote_average ?? 0),
    runtime: raw.runtime && raw.runtime > 0 ? raw.runtime : undefined,
  };
}

function toMovieList(payload: { results?: RawTitle[] }, kind: MediaKind = "movie"): CatalogItem[] {
  const results = payload.results ?? [];
  return results
    .map((raw) => toItem(raw, raw.media_type === "tv" ? "tv" : kind))
    .filter((item): item is CatalogItem => item !== null);
}

/** Deduplica por clave y limita el número de tarjetas por carrusel. */
const tidy = (items: CatalogItem[], limit = 20): CatalogItem[] => {
  const seen = new Set<string>();
  const out: CatalogItem[] = [];
  for (const item of items) {
    if (seen.has(item.key)) continue;
    seen.add(item.key);
    out.push(item);
    if (out.length >= limit) break;
  }
  return out;
};

async function row(
  key: string,
  title: string,
  subtitle: string,
  load: () => Promise<CatalogItem[]>,
): Promise<CatalogRow> {
  const cachedItems = cache.get(key);
  if (cachedItems) return { key, title, subtitle, items: cachedItems };
  const items = tidy(await load());
  cache.set(key, items);
  return { key, title, subtitle, items };
}

// ---------------------------------------------------------------------------
// Sagas: ids de colección curadas (TMDB no tiene un endpoint “destacadas”)
// ---------------------------------------------------------------------------

const COLLECTIONS: number[] = [10, 119, 2344, 1241, 9485, 87359, 328, 264];

/** Ficha completa de una colección con sus entregas ordenadas por fecha. */
export async function loadCollection(collectionId: number): Promise<CatalogItem | null> {
  const payload = await request<{ id: number; name: string; overview: string; poster_path: string | null; backdrop_path: string | null; parts?: RawTitle[] }>(
    `/collection/${collectionId}`,
  );
  const parts = [...(payload.parts ?? [])]
    .sort((a, b) => (a.release_date ?? "").localeCompare(b.release_date ?? ""))
    .map((raw) => toItem(raw, "movie"))
    .filter((item): item is CatalogItem => item !== null);
  if (!payload.id || parts.length === 0) return null;
  return {
    key: `collection-${payload.id}`,
    tmdbId: payload.id,
    kind: "collection",
    title: payload.name,
    overview: payload.overview,
    poster: posterUrl(payload.poster_path),
    backdrop: backdropUrl(payload.backdrop_path),
    year: parts[0]?.year ?? "",
    rating: 0,
    parts,
  };
}

/** Sagas curadas para la home y los accesos directos de la pestaña Colecciones. */
export async function popularCollections(): Promise<CatalogItem[]> {
  const settled = await Promise.allSettled(COLLECTIONS.map((id) => loadCollection(id)));
  return settled
    .filter((result): result is PromiseFulfilledResult<CatalogItem> => result.status === "fulfilled" && result.value !== null)
    .map((result) => result.value);
}

export interface CollectionSummary {
  id: number;
  name: string;
  poster: string | null;
  backdrop: string | null;
}

/** Búsqueda de sagas (`/search/collection`). */
export async function searchCollections(query: string): Promise<CollectionSummary[]> {
  const term = query.trim();
  if (term.length < 1 || !isTmdbConfigured()) return [];
  const payload = await request<{
    results?: Array<{ id?: number; name?: string; poster_path?: string | null; backdrop_path?: string | null }>;
  }>("/search/collection", { query: term, page: 1 });
  return (payload.results ?? [])
    .filter((raw) => raw.id && (raw.name || "").trim())
    .map((raw) => ({
      id: raw.id as number,
      name: (raw.name || "").trim(),
      poster: posterUrl(raw.poster_path ?? null),
      backdrop: backdropUrl(raw.backdrop_path ?? null),
    }));
}

/** Saga a la que pertenece una película (`belongs_to_collection`). */
export interface MovieSaga {
  name: string;
  parts: CatalogItem[];
}

export async function loadMovieSaga(tmdbId: number): Promise<MovieSaga | null> {
  if (!isTmdbConfigured()) return null;
  try {
    const raw = await request<RawTitle & { belongs_to_collection?: { id?: number; name?: string } | null }>(
      `/movie/${tmdbId}`,
    );
    const collection = raw.belongs_to_collection;
    if (!collection?.id) return null;
    const item = await loadCollection(collection.id);
    if (item) return { name: item.title, parts: item.parts ?? [] };
    return collection.name ? { name: collection.name, parts: [] } : null;
  } catch {
    return null;
  }
}

// ---------------------------------------------------------------------------
// Filas de la home
// ---------------------------------------------------------------------------

async function buildRows(): Promise<CatalogRow[]> {
  const [trending, popular, topRated, new4k, scifi, action, collections, tvTrending] = await Promise.allSettled([
    row("trending", "Tendencias", "Lo que todo el mundo está viendo", async () =>
      toMovieList(await request<{ results: RawTitle[] }>("/trending/movie/week")),
    ),
    row("popular", "Películas populares", "Los éxitos del momento", async () =>
      toMovieList(await request<{ results: RawTitle[] }>("/movie/popular", { region: "ES" })),
    ),
    row("top", "Mejor valoradas", "Clásicos con nota media altísima", async () =>
      toMovieList(await request<{ results: RawTitle[] }>("/movie/top_rated")),
    ),
    row("new4k", "Novedades 4K", "Estrenos recientes en máxima calidad", async () =>
      toMovieList(
        await request<{ results: RawTitle[] }>("/discover/movie", {
          sort_by: "primary_release_date.desc",
          "vote_count.gte": 60,
          "vote_average.gte": 6,
          "primary_release_date.lte": new Date().toISOString().slice(0, 10),
        }),
      ),
    ),
    row("scifi", "Ciencia ficción", "Mundos imposibles, futuros posibles", async () =>
      toMovieList(await request<{ results: RawTitle[] }>("/discover/movie", { with_genres: 878, sort_by: "popularity.desc" })),
    ),
    row("action", "Acción", "Adrenalina en 2160p", async () =>
      toMovieList(await request<{ results: RawTitle[] }>("/discover/movie", { with_genres: 28, sort_by: "popularity.desc" })),
    ),
    row("collections", "Sagas y colecciones", "Maratones completos, en orden", popularCollections),
    row("tv", "Series imprescindibles", "Temporadas completas para engancharse", async () =>
      toMovieList(await request<{ results: RawTitle[] }>("/trending/tv/week"), "tv"),
    ),
  ]);

  const rows: CatalogRow[] = [];
  for (const result of [trending, popular, topRated, new4k, scifi, action, collections, tvTrending]) {
    if (result.status === "fulfilled") rows.push(result.value);
  }
  return rows;
}

export interface Genre {
  id: number;
  name: string;
}

export type BrowseSort = "popular" | "top" | "recent";

/** `all`, un año `YYYY`, una década (`2010s`…) o `before1980`. */
export type BrowseYear = string;

export interface StreamingPlatform {
  id: number;
  name: string;
}

/** Plataformas de streaming en España (`watch_region=ES`). */
export const STREAMING_PLATFORMS: StreamingPlatform[] = [
  { id: 8, name: "Netflix" },
  { id: 119, name: "Prime Video" },
  { id: 337, name: "Disney+" },
  { id: 1899, name: "Max" },
  { id: 350, name: "Apple TV+" },
  { id: 149, name: "Movistar Plus+" },
  { id: 1773, name: "SkyShowtime" },
  { id: 63, name: "Filmin" },
];

export interface BrowseQuery {
  kind: "movie" | "tv";
  genreId: number | null;
  year: BrowseYear;
  sort: BrowseSort;
  /** Plataforma de streaming (null = todas). Filtra con `with_watch_providers`. */
  providerId: number | null;
  page: number;
}

export interface BrowsePage {
  items: CatalogItem[];
  page: number;
  totalPages: number;
}

const genreCache = new Map<"movie" | "tv", Genre[]>();
const browseCache = new Map<string, BrowsePage>();

function browseKey(query: BrowseQuery): string {
  return `${query.kind}|${query.genreId ?? 0}|${query.year}|${query.sort}|${query.providerId ?? 0}|${query.page}`;
}

function rememberBrowse(key: string, page: BrowsePage): void {
  if (browseCache.has(key)) browseCache.delete(key);
  browseCache.set(key, page);
  while (browseCache.size > 80) {
    const oldest = browseCache.keys().next().value;
    if (!oldest) break;
    browseCache.delete(oldest);
  }
}

export function cachedBrowse(query: BrowseQuery): BrowsePage | null {
  return browseCache.get(browseKey(query)) ?? null;
}

function yearParams(kind: "movie" | "tv", year: BrowseYear): Record<string, string | number> {
  if (year === "all") return {};
  const dateKey = kind === "movie" ? "primary_release_date" : "first_air_date";
  const yearKey = kind === "movie" ? "primary_release_year" : "first_air_date_year";
  if (/^\d{4}$/.test(year)) return { [yearKey]: year };
  const decades: Record<string, [string, string]> = {
    "2010s": ["2010-01-01", "2019-12-31"],
    "2000s": ["2000-01-01", "2009-12-31"],
    "1990s": ["1990-01-01", "1999-12-31"],
    "1980s": ["1980-01-01", "1989-12-31"],
  };
  if (year === "before1980") return { [`${dateKey}.lte`]: "1979-12-31" };
  const range = decades[year];
  if (!range) return {};
  return { [`${dateKey}.gte`]: range[0], [`${dateKey}.lte`]: range[1] };
}

export async function loadGenres(kind: "movie" | "tv"): Promise<Genre[]> {
  const cached = genreCache.get(kind);
  if (cached) return cached;
  if (!isTmdbConfigured()) return [];
  const payload = await request<{ genres?: Genre[] }>(`/genre/${kind}/list`);
  const genres = (payload.genres ?? []).filter((genre) => genre.id && genre.name.trim());
  genreCache.set(kind, genres);
  return genres;
}

/** Exploración de películas o series. `language` e `include_adult` los pone Rust. */
export async function browseCatalog(query: BrowseQuery): Promise<BrowsePage> {
  const key = browseKey(query);
  const cached = browseCache.get(key);
  if (cached) return cached;
  if (!isTmdbConfigured()) return { items: [], page: query.page, totalPages: 1 };

  const sortBy =
    query.sort === "top"
      ? "vote_average.desc"
      : query.sort === "recent"
        ? query.kind === "movie"
          ? "primary_release_date.desc"
          : "first_air_date.desc"
        : "popularity.desc";
  const params: Record<string, string | number | undefined> = {
    sort_by: sortBy,
    page: query.page,
    ...yearParams(query.kind, query.year),
  };
  if (query.genreId) params.with_genres = query.genreId;
  if (query.providerId) {
    params.watch_region = "ES";
    params.with_watch_providers = query.providerId;
  }
  if (query.sort === "top") params["vote_count.gte"] = 150;

  const payload = await request<{ results?: RawTitle[]; page?: number; total_pages?: number }>(
    `/discover/${query.kind}`,
    params,
  );
  const page: BrowsePage = {
    items: toMovieList({ results: payload.results }, query.kind),
    page: payload.page ?? query.page,
    totalPages: Math.max(1, Math.min(payload.total_pages ?? 1, 500)),
  };
  rememberBrowse(key, page);
  return page;
}

/** Filas de la home. Si TMDB falla o no hay key, devuelve datos de ejemplo. */
export async function loadHomeRows(): Promise<CatalogRow[]> {
  if (!isTmdbConfigured()) return SAMPLE_ROWS;
  try {
    const rows = await buildRows();
    return rows.length > 0 ? rows : SAMPLE_ROWS;
  } catch {
    return SAMPLE_ROWS;
  }
}

export interface PersonHit {
  id: number;
  name: string;
  /** Foto circular (`w185`). `null` si TMDB no tiene retrato. */
  profile: string | null;
  /** `Acting`, `Directing`… tal como lo devuelve TMDB. */
  department: string;
}

export interface FilmCredit extends CatalogItem {
  popularity: number;
  /** `YYYY-MM-DD` cuando TMDB la trae; vacío si no hay fecha. */
  date: string;
}

export interface PersonProfile {
  id: number;
  name: string;
  profile: string | null;
  department: string;
  biography: string;
  birthday: string;
  place: string;
}

/** Talk shows y noticiarios: no forman parte de la filmografía. */
const SKIP_GENRES = new Set([10767, 10763]);

interface RawPerson {
  id?: number;
  name?: string;
  profile_path?: string | null;
  known_for_department?: string | null;
  biography?: string;
  birthday?: string | null;
  place_of_birth?: string | null;
}

interface RawCredit {
  id?: number;
  media_type?: string;
  title?: string;
  name?: string;
  overview?: string;
  poster_path?: string | null;
  backdrop_path?: string | null;
  vote_average?: number;
  popularity?: number;
  release_date?: string;
  first_air_date?: string;
  genre_ids?: number[];
}

export function personRole(department: string): string {
  switch (department.trim().toLowerCase()) {
    case "acting":
      return "Actor";
    case "directing":
      return "Director";
    case "writing":
      return "Guion";
    default:
      return "Persona";
  }
}

function toPerson(raw: RawPerson): PersonHit | null {
  if (!raw.id || !Number.isFinite(raw.id)) return null;
  const name = (raw.name || "").trim();
  if (!name) return null;
  return {
    id: raw.id,
    name,
    profile: posterUrl(raw.profile_path ?? null, "w185"),
    department: (raw.known_for_department || "").trim(),
  };
}

/**
 * Actores y directores. Va aparte de `searchTitles` para que el catálogo de
 * películas y series siga siendo el mismo en móvil, TV y PC.
 */
export async function searchPeople(query: string): Promise<PersonHit[]> {
  const term = query.trim();
  if (term.length < 1 || !isTmdbConfigured()) return [];
  const payload = await request<{ results?: RawPerson[] }>("/search/person", { query: term, page: 1 });
  const seen = new Set<number>();
  const out: PersonHit[] = [];
  for (const raw of payload.results ?? []) {
    const person = toPerson(raw);
    if (!person || seen.has(person.id)) continue;
    seen.add(person.id);
    out.push(person);
    if (out.length >= 12) break;
  }
  return out;
}

function creditKind(raw: RawCredit): "movie" | "tv" | null {
  if (raw.media_type === "movie" || raw.media_type === "tv") return raw.media_type;
  return null;
}

/** Une reparto y equipo, quita talk shows y noticiarios, y deja un título por id. */
export function filmographyOf(credits: RawCredit[]): FilmCredit[] {
  const best = new Map<string, FilmCredit>();
  for (const raw of credits) {
    const kind = creditKind(raw);
    if (!kind || !raw.id || !Number.isFinite(raw.id)) continue;
    if ((raw.genre_ids ?? []).some((genre) => SKIP_GENRES.has(genre))) continue;
    const item = toItem(raw, kind);
    if (!item) continue;
    const credit: FilmCredit = {
      ...item,
      popularity: Number(raw.popularity ?? 0),
      date: (raw.release_date || raw.first_air_date || "").slice(0, 10),
    };
    const key = `${kind}-${raw.id}`;
    const previous = best.get(key);
    if (!previous || credit.popularity > previous.popularity) best.set(key, credit);
  }
  return [...best.values()];
}

export async function loadPerson(personId: number): Promise<{ profile: PersonProfile; works: FilmCredit[] }> {
  const [details, credits] = await Promise.all([
    request<RawPerson>(`/person/${personId}`),
    request<{ cast?: RawCredit[]; crew?: RawCredit[] }>(`/person/${personId}/combined_credits`),
  ]);
  const hit = toPerson(details);
  if (!hit) throw new Error("TMDB no devolvió esa persona");
  return {
    profile: {
      ...hit,
      biography: (details.biography || "").trim(),
      birthday: (details.birthday || "").trim(),
      place: (details.place_of_birth || "").trim(),
    },
    works: filmographyOf([...(credits.cast ?? []), ...(credits.crew ?? [])]),
  };
}

export interface CastMember {
  id: number;
  name: string;
  character: string;
  profile: string | null;
}

/** Reparto principal de una ficha (orden de cartel). */
export async function loadCast(item: CatalogItem): Promise<CastMember[]> {
  if (!isTmdbConfigured() || item.kind === "collection") return [];
  const payload = await request<{ cast?: Array<RawPerson & { character?: string; order?: number }> }>(
    `/${item.kind}/${item.tmdbId}/credits`,
  );
  return (payload.cast ?? [])
    .filter((raw) => raw.id && (raw.name || "").trim())
    .sort((a, b) => (a.order ?? 999) - (b.order ?? 999))
    .slice(0, 14)
    .map((raw) => ({
      id: raw.id as number,
      name: (raw.name || "").trim(),
      character: (raw.character || "").trim(),
      profile: posterUrl(raw.profile_path ?? null, "w185"),
    }));
}

export type SuggestHit =
  | {
      kind: "person";
      id: number;
      name: string;
      profile: string | null;
      knownFor: string;
      popularity: number;
    }
  | {
      kind: "movie" | "tv";
      item: CatalogItem;
      thumb: string | null;
      popularity: number;
    };

interface RawSuggest extends RawTitle {
  popularity?: number;
  profile_path?: string | null;
  known_for_department?: string | null;
  known_for?: Array<{ title?: string; name?: string }>;
}

const suggestCache = new Map<string, SuggestHit[]>();

function rememberSuggest(key: string, hits: SuggestHit[]): void {
  if (suggestCache.has(key)) suggestCache.delete(key);
  suggestCache.set(key, hits);
  if (suggestCache.size > 40) {
    const oldest = suggestCache.keys().next().value;
    if (oldest) suggestCache.delete(oldest);
  }
}

function knownForLine(raw: RawSuggest): string {
  return (raw.known_for ?? [])
    .map((entry) => (entry.title || entry.name || "").trim())
    .filter(Boolean)
    .slice(0, 2)
    .join(" · ");
}

function toSuggest(raw: RawSuggest): SuggestHit | null {
  if (!raw.id || !Number.isFinite(raw.id)) return null;
  const popularity = Number(raw.popularity ?? 0);
  if (raw.media_type === "person") {
    const name = (raw.name || "").trim();
    if (!name) return null;
    return {
      kind: "person",
      id: raw.id,
      name,
      profile: posterUrl(raw.profile_path ?? null, "w92"),
      knownFor: knownForLine(raw),
      popularity,
    };
  }
  if (raw.media_type !== "movie" && raw.media_type !== "tv") return null;
  const item = toItem(raw, raw.media_type);
  if (!item) return null;
  return {
    kind: raw.media_type,
    item,
    thumb: posterUrl(raw.poster_path ?? null, "w92"),
    popularity,
  };
}

/**
 * Sugerencias del desplegable (películas, series y personas).
 * `language` e `include_adult` los fija el proxy de Rust en cada petición.
 * La caché es por consulta normalizada para que borrar letras no vuelva a pedir.
 */
export function cachedSuggest(query: string): SuggestHit[] | null {
  const key = query.trim().toLowerCase();
  if (key.length < 2) return null;
  return suggestCache.get(key) ?? null;
}

export async function suggestSearch(query: string, signal?: AbortSignal): Promise<SuggestHit[]> {
  const term = query.trim();
  const key = term.toLowerCase();
  if (key.length < 2 || !isTmdbConfigured()) return [];
  const cached = suggestCache.get(key);
  if (cached) return cached;
  if (signal?.aborted) throw new DOMException("Aborted", "AbortError");

  const payload = await request<{ results?: RawSuggest[] }>("/search/multi", { query: term, page: 1 });
  const hits = (payload.results ?? [])
    .map(toSuggest)
    .filter((hit): hit is SuggestHit => hit !== null)
    .sort((a, b) => b.popularity - a.popularity)
    .slice(0, 8);
  rememberSuggest(key, hits);
  if (signal?.aborted) throw new DOMException("Aborted", "AbortError");
  return hits;
}

export async function searchTitles(query: string): Promise<CatalogItem[]> {
  const term = query.trim();
  if (term.length < 1) return [];
  if (!isTmdbConfigured()) {
    return SAMPLE_ITEMS.filter((item) => titleIncludes(item.title, term));
  }
  const payload = await request<{ results: RawTitle[] }>("/search/multi", { query: term, page: 1 });
  return (payload.results ?? [])
    .filter((raw) => raw.media_type !== "person")
    .map((raw) => toItem(raw, raw.media_type === "tv" ? "tv" : "movie"))
    .filter((item): item is CatalogItem => item !== null);
}

const recommendationsCache = new Map<string, CatalogItem[]>();

/** «También te puede gustar» de una película o serie. */
export async function loadRecommendations(item: CatalogItem): Promise<CatalogItem[]> {
  if (item.kind === "collection" || !isTmdbConfigured()) return [];
  const key = `${item.kind}-${item.tmdbId}`;
  const cached = recommendationsCache.get(key);
  if (cached) return cached;
  try {
    const payload = await request<{ results?: RawTitle[] }>(`/${item.kind}/${item.tmdbId}/recommendations`);
    const items = tidy(toMovieList({ results: payload.results }, item.kind));
    recommendationsCache.set(key, items);
    return items;
  } catch {
    return [];
  }
}

/** Duración y tagline de una ficha concreta (los listados no los traen). */
export async function loadDetails(item: CatalogItem): Promise<{ runtime?: number; tagline?: string }> {
  if (!isTmdbConfigured() || item.kind === "collection") return {};
  try {
    const payload = await request<RawTitle>(`/${item.kind}/${item.tmdbId}`);
    return {
      runtime: payload.runtime && payload.runtime > 0 ? payload.runtime : undefined,
      tagline: undefined,
    };
  } catch {
    return {};
  }
}

/**
 * Ficha de una serie por su TMDB ID (para las importadas de 1Fichier).
 *
 * Si TMDB no está configurado o falla se devuelve una ficha mínima con el
 * título conocido: el catálogo local sigue siendo navegable.
 */
export async function loadSeriesItem(tmdbId: number, fallbackTitle?: string): Promise<CatalogItem> {
  const base: CatalogItem = {
    key: `tv-${tmdbId}`,
    tmdbId,
    kind: "tv",
    title: fallbackTitle?.trim() || `Serie ${tmdbId}`,
    overview: "",
    poster: null,
    backdrop: null,
    year: "",
    rating: 0,
  };
  if (!isTmdbConfigured()) return base;
  try {
    const raw = await request<RawTitle>(`/tv/${tmdbId}`);
    return toItem(raw, "tv") ?? base;
  } catch {
    return base;
  }
}

/**
 * Ficha de una película por su TMDB ID (para las importadas de carpetas).
 *
 * Igual que `loadSeriesItem`: sin TMDB o si falla, ficha mínima navegable.
 */
export async function loadMovieItem(tmdbId: number, fallbackTitle?: string): Promise<CatalogItem> {
  const base: CatalogItem = {
    key: `movie-${tmdbId}`,
    tmdbId,
    kind: "movie",
    title: fallbackTitle?.trim() || `Película ${tmdbId}`,
    overview: "",
    poster: null,
    backdrop: null,
    year: "",
    rating: 0,
  };
  if (!isTmdbConfigured()) return base;
  try {
    const raw = await request<RawTitle>(`/movie/${tmdbId}`);
    return toItem(raw, "movie") ?? base;
  } catch {
    return base;
  }
}

/** Un episodio tal como lo pinta la ficha de una serie. */
export interface EpisodeInfo {
  episodeNumber: number;
  name: string;
  overview: string;
  /** Miniatura de TMDB (w300). */
  still: string | null;
  airDate: string;
}

interface RawSeason {
  episodes?: Array<{
    episode_number?: number;
    name?: string;
    overview?: string;
    still_path?: string | null;
    air_date?: string;
  }>;
}

/**
 * Episodios de una temporada con miniatura y sinopsis (`/tv/{id}/season/{n}`).
 *
 * Si TMDB no está configurado o falla, devuelve una lista vacía: la ficha
 * sigue mostrando los episodios que haya en el catálogo, sin enriquecer.
 */
export async function loadSeason(tmdbId: number, season: number): Promise<EpisodeInfo[]> {
  if (!isTmdbConfigured()) return [];
  const key = `${tmdbId}:${season}`;
  const cached = seasonCache.get(key);
  if (cached) return cached;
  try {
    const payload = await request<RawSeason>(`/tv/${tmdbId}/season/${season}`);
    const list = (payload.episodes ?? [])
      .filter((episode) => Number.isFinite(episode.episode_number))
      .map((episode) => {
        const number = Number(episode.episode_number);
        return {
          episodeNumber: number,
          name: (episode.name ?? "").trim() || `Episodio ${number}`,
          overview: (episode.overview ?? "").trim(),
          still: posterUrl(episode.still_path ?? null, "w300"),
          airDate: episode.air_date ?? "",
        };
      });
    // Solo se guarda lo que existe: un 404 puede ser pasajero.
    if (list.length > 0) seasonCache.set(key, list);
    return list;
  } catch {
    return [];
  }
}

/** Temporada tal y como la publica TMDB. */
export interface SeasonSummary {
  seasonNumber: number;
  episodeCount: number;
}

/** Temporadas reales de la serie (sin especiales ni temporadas vacías). */
export async function loadSeasonList(tmdbId: number): Promise<SeasonSummary[]> {
  const cached = seasonListCache.get(tmdbId);
  if (cached) return cached;
  if (!isTmdbConfigured()) return [];
  try {
    const payload = await request<{
      seasons?: Array<{ season_number?: number; episode_count?: number }>;
    }>(`/tv/${tmdbId}`);
    const list = (payload.seasons ?? [])
      .map((entry) => ({
        seasonNumber: Number(entry.season_number ?? 0),
        episodeCount: Number(entry.episode_count ?? 0),
      }))
      .filter((entry) => entry.seasonNumber > 0 && entry.episodeCount > 0)
      .sort((a, b) => a.seasonNumber - b.seasonNumber);
    if (list.length > 0) seasonListCache.set(tmdbId, list);
    return list;
  } catch {
    return [];
  }
}

/**
 * Episodios de TMDB para una "temporada" que el catálogo reparte distinto.
 *
 * Hay carpetas que dividen una serie en más temporadas que TMDB (Dragon Ball:
 * 153 capítulos en 6 carpetas, pero en TMDB todo cuelga de la temporada 1).
 * Cuando TMDB solo publica una temporada, se indexa en plano: la temporada 3
 * empieza donde acaba la 2, así que cada episodio conserva su miniatura y su
 * sinopsis. Devuelve `[]` si el reparto no se puede deducir.
 */
export async function loadFlatSeason(
  tmdbId: number,
  layout: Array<{ season: number; episodes: number }>,
  season: number,
): Promise<EpisodeInfo[]> {
  const summaries = await loadSeasonList(tmdbId);
  if (summaries.length !== 1) return [];
  const all = await loadSeason(tmdbId, summaries[0].seasonNumber);
  if (all.length === 0) return [];

  const index = layout.findIndex((entry) => entry.season === season);
  if (index < 0) return [];
  const offset = layout.slice(0, index).reduce((sum, entry) => sum + entry.episodes, 0);
  const count = layout[index].episodes;

  const out: EpisodeInfo[] = [];
  for (let number = 1; number <= count; number += 1) {
    const info = all[offset + number - 1];
    if (!info) break;
    out.push({ ...info, episodeNumber: number });
  }
  return out;
}

// ---------------------------------------------------------------------------
// Datos de ejemplo (sin key o sin red)
// ---------------------------------------------------------------------------

const sample = (
  kind: MediaKind,
  tmdbId: number,
  title: string,
  year: string,
  rating: number,
  overview: string,
  poster: string | null,
): CatalogItem => ({
  key: `${kind}-${tmdbId}`,
  tmdbId,
  kind,
  title,
  overview,
  poster: poster ? `${IMAGE}/w500${poster}` : null,
  backdrop: null,
  year,
  rating,
});

const SAMPLE_ITEMS: CatalogItem[] = [
  sample("movie", 693134, "Dune: Parte Dos", "2024", 8.2, "Paul Atreides se une a los Fremen para vengar la conspiración que destruyó a su familia.", "/1pdfLvkbY9ohJlCjQH2CZjjYVvJ.jpg"),
  sample("movie", 157336, "Interstellar", "2014", 8.4, "Un grupo de exploradores atraviesa un agujero de gusano para salvar a la humanidad.", "/gEU2QniE6E77NI6lCU6MxlNBvIx.jpg"),
  sample("movie", 27205, "Origen", "2010", 8.4, "Un ladrón que roba secretos a través de los sueños recibe el encargo inverso.", "/oYuLEt3zVCKq57qu2F8dT7NIa6f.jpg"),
  sample("movie", 155, "El caballero oscuro", "2008", 8.5, "Batman se enfrenta al Joker en una guerra por el alma de Gotham.", "/qJ2tW6WMUDux911r6m7haRef0WH.jpg"),
  sample("movie", 603, "Matrix", "1999", 8.2, "Un hacker descubre que la realidad es una simulación construida por las máquinas.", "/f89U3ADr1oiB1s9GkdPOEpXUk5H.jpg"),
  sample("movie", 120, "El Señor de los Anillos: La Comunidad del Anillo", "2001", 8.4, "Frodo hereda un anillo con el poder de dominar la Tierra Media.", "/6oom5QYQ2yQTMJIbnvbkBL9cHo6.jpg"),
  sample("movie", 872585, "Oppenheimer", "2023", 8.1, "El científico que lideró el Proyecto Manhattan y su peso moral.", "/8Gxv8gSFCU0XGDykEGv7zR1n2ua.jpg"),
  sample("movie", 361743, "Top Gun: Maverick", "2022", 8.2, "Maverick entrena a una nueva generación para una misión imposible.", "/62HCnUTziyWcpDaBO2i1DX17ljH.jpg"),
  sample("movie", 335984, "Blade Runner 2049", "2017", 7.6, "Un blade runner descubre un secreto capaz de hundir lo que queda de sociedad.", "/gajva2L0rPYkEWjzgFlBXCAVBE5.jpg"),
  sample("movie", 496243, "Parásitos", "2019", 8.5, "Una familia sin recursos se infiltra poco a poco en una casa acaudalada.", "/7IiTTgloJzvGI1TAYymCfbfl3vT.jpg"),
  sample("movie", 76341, "Mad Max: Furia en la carretera", "2015", 7.7, "Max y Furiosa huyen por un desierto post-apocalíptico.", "/hA2ple9q4qnwxp3hKVNhroipsir.jpg"),
  sample("movie", 129, "El viaje de Chihiro", "2001", 8.6, "Chihiro queda atrapada en un mundo de espíritus y debe trabajar para liberarse.", "/39wmItIWsg5sZMyRUHLkWBcuVCM.jpg"),
];

const SAMPLE_ROWS: CatalogRow[] = [
  { key: "trending", title: "Tendencias", subtitle: "Lo que todo el mundo está viendo", items: SAMPLE_ITEMS.slice(0, 8) },
  { key: "popular", title: "Películas populares", subtitle: "Los éxitos del momento", items: SAMPLE_ITEMS.slice(4) },
  { key: "top", title: "Mejor valoradas", subtitle: "Clásicos con nota media altísima", items: [...SAMPLE_ITEMS].reverse() },
  { key: "new4k", title: "Novedades 4K", subtitle: "Estrenos recientes en máxima calidad", items: SAMPLE_ITEMS.slice(2, 10) },
  { key: "scifi", title: "Ciencia ficción", subtitle: "Mundos imposibles, futuros posibles", items: SAMPLE_ITEMS.filter((item) => [693134, 157336, 27205, 603, 335984].includes(item.tmdbId)) },
  { key: "action", title: "Acción", subtitle: "Adrenalina en 2160p", items: SAMPLE_ITEMS.filter((item) => [155, 76341, 361743, 872585].includes(item.tmdbId)) },
  { key: "collections", title: "Sagas y colecciones", subtitle: "Maratones completos, en orden", items: [] },
];

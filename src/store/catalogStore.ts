import { invoke } from "@tauri-apps/api/core";
import { create } from "zustand";
import {
  DEMO_HINT,
  LOCAL_CATALOG,
  bestSource,
  mergeCatalogs,
  normalizeCatalog,
  sourcesFor,
  type CatalogEntry,
  type CatalogSource,
} from "../data/catalogSources";
import {
  importFolder as fetchFolder,
  mediaTypeOf,
  sourcesFromFolder,
  type ImportKind,
  type ImportedSubfolder,
} from "../services/folderImport";
import { qualityAlternatives, qualityKey } from "../lib/quality";
import { addToPrivateCatalog, type PrivateCatalogInput } from "../services/privateCatalog";
import { loadHomeRows, loadMovieItem, loadSeriesItem, type CatalogItem, type CatalogRow } from "../services/tmdb";
import type { CatalogProfile } from "./settingsStore";
import { loadSource, tauriAvailable, usePlayerStore } from "./playerStore";
import { loadLibrary, saveLibrary, type LibraryKey } from "../services/library";
import { nebulaTitleSources, refreshNebulaCatalog } from "../services/nebula";

export type ActiveView = "home" | "player";
export type HomeTab = "home" | "movies" | "series" | "collections" | "watchlist";

export interface SavedItem {
  key: string;
  tmdbId: number;
  kind: "movie" | "tv";
  title: string;
  poster: string | null;
  backdrop: string | null;
  year: string;
  rating: number;
  overview: string;
  runtime?: number;
}

export interface ContinueEntry extends SavedItem {
  /** Segundo exacto. Con Trakt y sin duración conocida puede ser 0 y manda `resumeRatio`. */
  lastPosition: number;
  duration: number;
  updatedAt: number;
  season?: number;
  episode?: number;
  /** 0..1. Lo rellena la reproducción local y, si es más reciente, Trakt. */
  resumeRatio?: number;
  /** Fuente con la que se dejó, para retomar sin volver a buscar. */
  source?: CatalogSource;
}

/** Título importado de una carpeta compartida y guardado en el catálogo local. */
export interface ImportedEntry {
  tmdbId: number;
  /** `movie` o `tv`: decide la ficha y cómo se agrupan las fuentes. */
  mediaType: "movie" | "tv";
  title: string;
  /** Carpeta de origen (`1fichier.com/dir/…` o `mediafire.com/folder/…`). */
  url: string;
  sources: CatalogSource[];
  importedAt: number;
  /** Metadatos TMDB que añade el alta de una fuente verificada (opcionales). */
  year?: string;
  poster?: string | null;
  backdrop?: string | null;
  overview?: string;
  rating?: number;
  imdbId?: string;
  /** `true` si entró desde «Verificar ES y añadir al catálogo». */
  verifiedEs?: boolean;
}

/** Resultado de importar una carpeta desde Ajustes. */
export interface FolderImportResult {
  error: string | null;
  /** Subcarpetas de la raíz cuando no hay archivos directos (MediaFire). */
  subfolders: ImportedSubfolder[];
}

export interface Playback {
  item: CatalogItem;
  source: CatalogSource;
}

const CONTINUE_KEY = "mi-reproductor.continue.v1";
const WATCHLIST_KEY = "mi-reproductor.watchlist.v1";
const IMPORTS_KEY = "mi-reproductor.imports.v1";
const MAX_CONTINUE = 20;

/** Clave de `localStorage` → nombre del fichero en la biblioteca del backend. */
const LIBRARY_KEYS: Record<string, LibraryKey> = {
  [CONTINUE_KEY]: "continue",
  [WATCHLIST_KEY]: "watchlist",
  [IMPORTS_KEY]: "imports",
};

/** Las importaciones entran al catálogo como cualquier otra entrada. */
const entriesOfImports = (imports: ImportedEntry[]): CatalogEntry[] =>
  imports.map((entry) => ({
    tmdbId: entry.tmdbId,
    mediaType: entry.mediaType,
    title: entry.title,
    sources: entry.sources,
  }));

/** Importaciones tolerando las antiguas (siempre eran series). */
const normalizeImports = (entries: ImportedEntry[]): ImportedEntry[] =>
  entries.map((entry) => ({
    ...entry,
    mediaType: entry.mediaType === "movie" ? "movie" : "tv",
  }));

/** Importaciones guardadas, tolerando las antiguas (siempre eran series). */
const readImports = (): ImportedEntry[] => normalizeImports(readList<ImportedEntry>(IMPORTS_KEY));

/**
 * Catálogo completo: ejemplo + orígenes remotos + importaciones.
 *
 * Las importaciones van al final para que sus fuentes manden sobre las del
 * origen remoto: son las que el usuario acaba de añadir a mano.
 */
const buildCatalog = (
  imports: ImportedEntry[],
  remote: CatalogEntry[],
  nebula: CatalogEntry[] = [],
): CatalogEntry[] =>
  mergeCatalogs(
    mergeCatalogs(mergeCatalogs(LOCAL_CATALOG, remote), nebula),
    entriesOfImports(imports),
  );

/**
 * Une fuentes de varias carpetas de la misma serie (una por temporada).
 *
 * La clave es la URL del archivo: reimportar la misma carpeta sustituye cada
 * fuente por la nueva, e importar otra temporada añade sin duplicar.
 */
const mergeSources = (base: CatalogSource[], extra: CatalogSource[]): CatalogSource[] => {
  const byUri = new Map<string, CatalogSource>();
  for (const source of [...base, ...extra]) byUri.set(source.uri, source);
  return [...byUri.values()].sort(
    (a, b) => (a.season ?? 0) - (b.season ?? 0) || (a.episode ?? 0) - (b.episode ?? 0),
  );
};

function readList<T>(key: string): T[] {
  try {
    const raw = window.localStorage.getItem(key);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as unknown;
    return Array.isArray(parsed) ? (parsed as T[]) : [];
  } catch {
    return [];
  }
}

/** Copia en `localStorage` (caché de arranque). */
function writeLocal<T>(key: string, value: T[]): void {
  try {
    window.localStorage.setItem(key, JSON.stringify(value));
  } catch {
    /* sin espacio o sin localStorage: seguimos en memoria */
  }
}

/**
 * Guarda la lista en la caché y en la biblioteca del backend. El fichero es lo
 * que comparten dev y la app compilada: sin él, cada origen del webview tendría
 * sus propias importaciones (y el portable se quedaba sin episodios).
 */
function writeList<T>(key: string, value: T[]): void {
  writeLocal(key, value);
  const name = LIBRARY_KEYS[key];
  if (name) saveLibrary(name, value);
}

function message(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return "no pude cargar el catálogo";
}

const savedOf = (item: CatalogItem): SavedItem => ({
  key: item.key,
  tmdbId: item.tmdbId,
  kind: item.kind === "tv" ? "tv" : "movie",
  title: item.title,
  poster: item.poster,
  backdrop: item.backdrop,
  year: item.year,
  rating: item.rating,
  overview: item.overview,
  runtime: item.runtime,
});

export function continueFraction(entry: ContinueEntry | undefined): number | undefined {
  if (!entry) return undefined;
  if (entry.duration > 1 && entry.lastPosition > 0) {
    return Math.min(1, entry.lastPosition / entry.duration);
  }
  if (entry.resumeRatio && entry.resumeRatio > 0) return Math.min(1, entry.resumeRatio);
  return undefined;
}

/** Ficha de «Continuar viendo»: el año lleva el capítulo para reconocerlo en la fila. */
export function itemOfContinue(entry: ContinueEntry): CatalogItem {
  const item = itemOfSaved(entry);
  if (!entry.season || !entry.episode) return item;
  const tag = `T${entry.season} E${entry.episode}`;
  return { ...item, year: item.year ? `${tag} · ${item.year}` : tag };
}

export const itemOfSaved = (saved: SavedItem): CatalogItem => ({
  key: saved.key,
  tmdbId: saved.tmdbId,
  kind: saved.kind,
  title: saved.title,
  overview: saved.overview,
  poster: saved.poster,
  backdrop: saved.backdrop,
  year: saved.year,
  rating: saved.rating,
  runtime: saved.runtime,
});

interface CatalogState {
  activeView: ActiveView;
  tab: HomeTab;
  query: string;
  rows: CatalogRow[];
  loadingRows: boolean;
  /** Se pidió otra carga con `force` mientras había una en marcha. */
  rowsDirty: boolean;
  detail: CatalogItem | null;
  /** Persona cuya filmografía está abierta. */
  personId: number | null;
  /** Persona desde la que se abrió la ficha actual, para volver a ella al cerrarla. */
  detailFromPerson: number | null;
  playback: Playback | null;
  catalog: CatalogEntry[];
  /** Entradas cargadas de orígenes remotos; se recombinan con las importaciones. */
  remoteEntries: CatalogEntry[];
  /** Fuentes Nebula del título abierto (se leen de SQLite al abrir la ficha). */
  nebulaByTmdb: Record<number, CatalogSource[]>;
  nebulaStatus: string | null;
  catalogUrl: string;
  catalogStatus: string | null;
  continueList: ContinueEntry[];
  watchlist: SavedItem[];
  /** Series importadas de carpetas compartidas (1Fichier/MediaFire), en localStorage. */
  imports: ImportedEntry[];
  notice: string | null;

  setActiveView: (view: ActiveView) => void;
  setTab: (tab: HomeTab) => void;
  setQuery: (query: string) => void;
  refreshRows: (force?: boolean) => Promise<void>;
  openDetail: (item: CatalogItem) => void;
  closeDetail: () => void;
  openPerson: (personId: number) => void;
  closePerson: () => void;
  beginPlayback: (item: CatalogItem, source: CatalogSource) => void;
  endPlayback: () => void;
  /** Entra al reproductor sin ficha de catálogo (URL/magnet escrito a mano). */
  beginManualPlayback: () => void;
  sourcesOf: (item: CatalogItem) => CatalogSource[];
  toggleWatchlist: (item: CatalogItem) => void;
  recordProgress: (timePos: number, duration: number) => void;
  removeContinue: (key: string) => void;
  clearContinue: () => void;
  /** Mezcla el «seguir viendo» de Trakt. El guardado local más reciente no se pisa. */
  mergeTrakt: (
    rows: Array<{
      tmdbId: number;
      kind: string;
      title: string;
      year: string;
      season?: number;
      episode?: number;
      progress: number;
      pausedAt: string;
    }>,
  ) => void;
  clearWatchlist: () => void;
  resetCatalog: () => void;
  loadCatalogSource: (source: string) => Promise<boolean>;
  applyCatalogs: (profiles: CatalogProfile[]) => Promise<void>;
  /** Sincroniza NBX (Python). Las fuentes se leen por título al abrir la ficha. */
  syncNebulaCatalog: (exportOnly?: boolean) => Promise<boolean>;
  loadNebulaTitle: (tmdbId: number) => Promise<void>;
  /** Importa una carpeta de 1Fichier (`/dir/`) o MediaFire (`/folder/`) al catálogo local. */
  importFolder: (params: {
    url: string;
    tmdbId: number;
    title: string;
    /** `series` (por defecto) o `movies` (sin numeración de episodio). */
    kind?: ImportKind;
  }) => Promise<FolderImportResult>;
  removeImport: (tmdbId: number) => void;
  /** Alta de una fuente verificada (audio ES comprobado) en el catálogo privado. */
  addVerifiedSource: (
    input: PrivateCatalogInput,
  ) => Promise<{ ok: boolean; added: boolean; message: string }>;
  setNotice: (notice: string | null) => void;
  /**
   * Trae de disco las importaciones, "seguir viendo" y mi lista. Si el fichero
   * aún no existe, sube lo que hubiera en `localStorage` (migración desde dev).
   */
  syncLibrary: () => Promise<void>;
  hydrate: () => void;
}

export const useCatalogStore = create<CatalogState>((set, get) => ({
  activeView: "home",
  tab: "home",
  query: "",
  rows: [],
  loadingRows: false,
  rowsDirty: false,
  detail: null,
  personId: null,
  detailFromPerson: null,
  playback: null,
  catalog: LOCAL_CATALOG,
  remoteEntries: [],
  nebulaByTmdb: {},
  nebulaStatus: null,
  catalogUrl: "",
  catalogStatus: null,
  continueList: [],
  watchlist: [],
  imports: [],
  notice: null,

  setActiveView: (activeView) => set({ activeView }),
  setTab: (tab) => set({ tab, query: "" }),
  setQuery: (query) => set({ query }),

  refreshRows: async (force = false) => {
    // Si ya hay una carga en marcha (TMDB tarda), se apunta para repetirla al
    // terminar: así las importaciones que llegan de disco no se pierden.
    if (get().loadingRows) {
      if (force) set({ rowsDirty: true });
      return;
    }
    if (!force && get().rows.length > 0) return;
    set({ loadingRows: true, rowsDirty: false });
    // Una TMDB lenta o un título borrado no deben dejar la portada cargando
    // para siempre ni impedir que se vean las filas ya conocidas.
    let rows: CatalogRow[];
    try {
      rows = await loadHomeRows();
    } catch {
      set({ loadingRows: false });
      if (get().rowsDirty) {
        set({ rowsDirty: false });
        void get().refreshRows(true);
      }
      return;
    }
    // Los títulos importados van primero: son los del usuario.
    const imports = get().imports;
    if (imports.length > 0) {
      const items = await Promise.all(
        imports.map((entry) =>
          entry.mediaType === "movie"
            ? loadMovieItem(entry.tmdbId, entry.title).catch(() => null)
            : loadSeriesItem(entry.tmdbId, entry.title).catch(() => null),
        ),
      );
      const kept = imports
        .map((entry, index) => ({ entry, item: items[index] }))
        .filter((row): row is { entry: ImportedEntry; item: CatalogItem } => row.item !== null);
      const seriesItems = kept
        .filter((row) => row.entry.mediaType !== "movie")
        .map((row) => row.item);
      const movieItems = kept
        .filter((row) => row.entry.mediaType === "movie")
        .map((row) => row.item);
      const subtitle = "Títulos de tu catálogo privado";
      const extra: CatalogRow[] = [];
      if (seriesItems.length > 0) {
        extra.push({
          key: "imported-tv",
          title: "Mis series importadas",
          subtitle,
          items: seriesItems,
        });
      }
      if (movieItems.length > 0) {
        extra.push({
          key: "imported-movie",
          title: "Mis películas importadas",
          subtitle,
          items: movieItems,
        });
      }
      rows.unshift(...extra);
    }
    set({ rows, loadingRows: false });
    if (get().rowsDirty) {
      set({ rowsDirty: false });
      void get().refreshRows(true);
    }
  },

  openDetail: (detail) =>
    set((state) => ({ detail, detailFromPerson: state.personId, personId: null })),
  closeDetail: () =>
    set((state) => ({ detail: null, personId: state.detailFromPerson, detailFromPerson: null })),
  openPerson: (personId) => set({ personId }),
  closePerson: () => set({ personId: null }),

  beginPlayback: (item, source) => set({ playback: { item, source }, activeView: "player" }),
  endPlayback: () => set({ playback: null, activeView: "home" }),
  beginManualPlayback: () => set({ playback: null, activeView: "player", detail: null, personId: null, detailFromPerson: null }),

  sourcesOf: (item) => {
    if (item.kind === "collection") return [];
    const base = sourcesFor(item.tmdbId, get().catalog);
    const extra = get().nebulaByTmdb[item.tmdbId] ?? [];
    if (extra.length === 0) return base;
    const seen = new Set(base.map((source) => source.uri));
    return [...base, ...extra.filter((source) => !seen.has(source.uri))];
  },

  toggleWatchlist: (item) =>
    set((state) => {
      const saved = savedOf(item);
      const exists = state.watchlist.some((entry) => entry.key === saved.key);
      const watchlist = exists
        ? state.watchlist.filter((entry) => entry.key !== saved.key)
        : [saved, ...state.watchlist];
      writeList(WATCHLIST_KEY, watchlist);
      return { watchlist };
    }),

  recordProgress: (timePos, duration) =>
    set((state) => {
      const playback = state.playback;
      if (!playback || playback.item.kind === "collection") return {};
      if (!Number.isFinite(duration) || duration < 8 || !Number.isFinite(timePos)) return {};
      if (timePos < 5) return {};

      const movieFinished = playback.item.kind !== "tv" && timePos / duration >= 0.96;
      const rest = state.continueList.filter((entry) => entry.key !== playback.item.key);
      if (movieFinished) {
        writeList(CONTINUE_KEY, rest);
        return { continueList: rest };
      }

      const entry: ContinueEntry = {
        ...savedOf(playback.item),
        lastPosition: timePos,
        duration,
        updatedAt: Date.now(),
        season: playback.source.season,
        episode: playback.source.episode,
        resumeRatio: timePos / duration,
        source: playback.source,
      };
      const continueList = [entry, ...rest].slice(0, MAX_CONTINUE);
      writeList(CONTINUE_KEY, continueList);
      return { continueList };
    }),

  removeContinue: (key) =>
    set((state) => {
      const continueList = state.continueList.filter((entry) => entry.key !== key);
      writeList(CONTINUE_KEY, continueList);
      return { continueList };
    }),

  clearContinue: () => {
    writeList(CONTINUE_KEY, []);
    set({ continueList: [] });
  },

  mergeTrakt: (rows) =>
    set((state) => {
      let continueList = [...state.continueList];
      for (const row of rows) {
        if (!row.tmdbId || !row.title) continue;
        const key = row.kind === "tv" ? `tv-${row.tmdbId}` : `movie-${row.tmdbId}`;
        const at = Date.parse(row.pausedAt) || 0;
        const ratio = Math.min(0.99, Math.max(0, row.progress));
        const index = continueList.findIndex((entry) => entry.key === key);
        if (index >= 0) {
          const current = continueList[index];
          if (current.updatedAt >= at) continue;
          continueList[index] = {
            ...current,
            season: row.season ?? current.season,
            episode: row.episode ?? current.episode,
            resumeRatio: ratio,
            lastPosition: current.duration > 1 ? ratio * current.duration : current.lastPosition,
            updatedAt: at || current.updatedAt,
          };
        } else {
          continueList.unshift({
            key,
            tmdbId: row.tmdbId,
            kind: row.kind === "tv" ? "tv" : "movie",
            title: row.title,
            poster: null,
            backdrop: null,
            year: row.year,
            rating: 0,
            overview: "",
            lastPosition: 0,
            duration: 0,
            resumeRatio: ratio,
            season: row.season,
            episode: row.episode,
            updatedAt: at || Date.now(),
          });
        }
      }
      continueList = continueList.slice(0, MAX_CONTINUE);
      writeList(CONTINUE_KEY, continueList);
      return { continueList };
    }),

  clearWatchlist: () => {
    writeList(WATCHLIST_KEY, []);
    set({ watchlist: [] });
  },

  resetCatalog: () =>
    set({
      catalog: buildCatalog(get().imports, get().remoteEntries),
      remoteEntries: [],
      catalogUrl: "",
      catalogStatus: null,
    }),

  importFolder: async ({ url, tmdbId, title, kind = "series" }) => {
    const clean = url.trim();
    const noun = kind === "movies" ? "película" : "serie";
    if (!clean) {
      return {
        error: "pega la URL de la carpeta (1fichier.com/dir/… o mediafire.com/folder/…)",
        subfolders: [],
      };
    }
    if (!Number.isFinite(tmdbId) || tmdbId <= 0) {
      return { error: `indica el TMDB ID de la ${noun}`, subfolders: [] };
    }
    set({ catalogStatus: "Importando carpeta compartida…" });
    try {
      const folder = await fetchFolder(clean, Math.trunc(tmdbId), kind);

      // La raíz solo tiene subcarpetas (MediaFire): se ofrecen para elegir.
      if (folder.subfolders.length > 0) {
        set({
          catalogStatus: `La carpeta tiene ${folder.subfolders.length} subcarpetas: elige cuál importar`,
        });
        return { error: null, subfolders: folder.subfolders };
      }

      const sources = sourcesFromFolder(folder);
      if (sources.length === 0) {
        set({ catalogStatus: "La carpeta no tenía archivos válidos." });
        return { error: "la carpeta no tenía archivos válidos", subfolders: [] };
      }

      // Importar otra carpeta del mismo título (otra temporada, otra versión)
      // suma fuentes en vez de pisar las que ya había.
      const id = Math.trunc(tmdbId);
      const mediaType = mediaTypeOf(folder);
      const previous = get().imports.find((item) => item.tmdbId === id);
      const entry: ImportedEntry = {
        tmdbId: id,
        mediaType,
        title: title.trim() || previous?.title || `${noun === "película" ? "Película" : "Serie"} ${id}`,
        url: clean,
        sources: mergeSources(previous?.sources ?? [], sources),
        importedAt: Date.now(),
      };
      const imports = [entry, ...get().imports.filter((item) => item.tmdbId !== id)];
      writeList(IMPORTS_KEY, imports);
      let detail: string;
      if (mediaType === "movie") {
        const total = entry.sources.length;
        detail = `${total} ${total === 1 ? "fuente" : "fuentes"}`;
      } else {
        const seasons = new Set(entry.sources.map((source) => source.season ?? 1)).size;
        detail = `${entry.sources.length} episodios en ${seasons} ${
          seasons === 1 ? "temporada" : "temporadas"
        }`;
      }
      // En serie, los vídeos sin número se descartan: se avisa para que no
      // parezca que faltan episodios por un fallo.
      const skipped =
        folder.skipped > 0
          ? ` · ${folder.skipped} ${folder.skipped === 1 ? "archivo descartado" : "archivos descartados"}${
              mediaType === "tv" ? " (sin número de episodio: prueba el modo película)" : ""
            }`
          : "";
      set({
        imports,
        catalog: buildCatalog(imports, get().remoteEntries),
        catalogStatus: `«${entry.title}» importada · ${detail}${skipped}`,
      });
      void get().refreshRows(true);
      return { error: null, subfolders: [] };
    } catch (error) {
      const detail = message(error);
      set({ catalogStatus: `No pude importar la carpeta: ${detail}` });
      return { error: detail, subfolders: [] };
    }
  },

  removeImport: (tmdbId) => {
    const imports = get().imports.filter((entry) => entry.tmdbId !== tmdbId);
    writeList(IMPORTS_KEY, imports);
    set({
      imports,
      catalog: buildCatalog(imports, get().remoteEntries),
      catalogStatus: imports.length === 0 ? null : get().catalogStatus,
    });
    void get().refreshRows(true);
  },

  addVerifiedSource: async (input) => {
    try {
      // Rust escribe el fichero y devuelve la lista ya fusionada: aquí solo se
      // adopta el estado (la caché de `localStorage` se actualiza sin volver a
      // guardar en disco, que ya lo hizo el backend).
      const result = await addToPrivateCatalog(input);
      const imports = normalizeImports(result.entries ?? []);
      writeLocal(IMPORTS_KEY, imports);
      set({
        imports,
        catalog: buildCatalog(imports, get().remoteEntries),
        catalogStatus: result.message,
      });
      void get().refreshRows(true);
      return { ok: true, added: result.added, message: result.message };
    } catch (error) {
      const detail = message(error);
      set({ catalogStatus: `No pude añadir al catálogo: ${detail}` });
      return { ok: false, added: false, message: detail };
    }
  },

  syncNebulaCatalog: async (exportOnly = false) => {
    if (!tauriAvailable()) {
      set({ nebulaStatus: "Abre la app de escritorio para sincronizar Nebula." });
      return false;
    }
    set({ nebulaStatus: exportOnly ? "Comprobando catálogo Nebula…" : "Sincronizando catálogo Nebula…" });
    try {
      const result = await refreshNebulaCatalog(exportOnly);
      const tally = `${result.movies} películas · ${result.series} series · ${result.links} enlaces`;
      set({
        nebulaByTmdb: {},
        nebulaStatus: `${result.message} · ${tally}. Las fuentes aparecen al abrir un título.`,
      });
      return true;
    } catch (error) {
      set({ nebulaStatus: message(error) });
      return false;
    }
  },

  loadNebulaTitle: async (tmdbId) => {
    if (!tauriAvailable() || !Number.isFinite(tmdbId) || tmdbId <= 0) return;
    if (Object.prototype.hasOwnProperty.call(get().nebulaByTmdb, tmdbId)) return;
    try {
      const json = await nebulaTitleSources(tmdbId);
      const entries = normalizeCatalog(JSON.parse(json) as unknown);
      const sources = entries.flatMap((entry) => entry.sources);
      set({ nebulaByTmdb: { ...get().nebulaByTmdb, [tmdbId]: sources } });
    } catch (error) {
      set({
        nebulaByTmdb: { ...get().nebulaByTmdb, [tmdbId]: [] },
        nebulaStatus: message(error),
      });
    }
  },

  applyCatalogs: async (profiles) => {
    const active = profiles.filter((profile) => profile.enabled && profile.url.trim());
    if (active.length === 0) {
      // Sin orígenes activos volvemos al catálogo de ejemplo + importados.
      set({
        catalog: buildCatalog(get().imports, []),
        remoteEntries: [],
        catalogUrl: "",
        catalogStatus: null,
      });
      return;
    }
    if (!tauriAvailable()) return;
    set({ catalogStatus: "Cargando catálogos…" });

    // Un catálogo privado sin credenciales no debe impedir que carguen los demás:
    // se acumulan los fallos y se muestran juntos.
    const entries: CatalogEntry[] = [];
    const loaded: string[] = [];
    const failures: string[] = [];
    for (const profile of active) {
      try {
        const json = await invoke<string>("catalog_load", {
          source: profile.url.trim(),
          // El backend resuelve URL y credenciales a partir del perfil.
          profileId: profile.id,
        });
        entries.push(...normalizeCatalog(JSON.parse(json) as unknown));
        loaded.push(profile.label || profile.id);
      } catch (error) {
        failures.push(`${profile.label || profile.id}: ${message(error)}`);
      }
    }

    if (entries.length === 0) {
      set({ catalogStatus: failures.join(" · ") || "los catálogos no tienen entradas válidas" });
      return;
    }

    const tally = `${entries.length} ${entries.length === 1 ? "título" : "títulos"} con fuentes`;
    set({
      catalog: buildCatalog(get().imports, entries),
      remoteEntries: entries,
      catalogUrl: loaded.join(" · "),
      catalogStatus:
        failures.length > 0
          ? `Catálogos cargados · ${tally} · ${failures.length} con error: ${failures.join(" · ")}`
          : `Catálogos cargados · ${tally}`,
    });
  },

  loadCatalogSource: async (source) => {
    if (!tauriAvailable()) {
      set({ catalogStatus: "Abre la app con npm run tauri dev para cargar catálogos." });
      return false;
    }
    set({ catalogStatus: "Cargando catálogo…" });
    try {
      const json = await invoke<string>("catalog_load", { source, profileId: null });
      const entries = normalizeCatalog(JSON.parse(json) as unknown);
      if (entries.length === 0) throw new Error("el JSON no tiene entradas válidas (tmdbId + sources)");
      set({
        catalog: buildCatalog(get().imports, entries),
        remoteEntries: entries,
        catalogUrl: source,
        catalogStatus: `Catálogo cargado · ${entries.length} ${entries.length === 1 ? "título" : "títulos"} con fuentes`,
      });
      return true;
    } catch (error) {
      set({ catalogStatus: message(error) });
      return false;
    }
  },

  setNotice: (notice) => set({ notice }),

  syncLibrary: async () => {
    if (!tauriAvailable()) return;
    const [diskImports, diskContinue, diskWatchlist] = await Promise.all([
      loadLibrary<ImportedEntry>("imports"),
      loadLibrary<ContinueEntry>("continue"),
      loadLibrary<SavedItem>("watchlist"),
    ]);

    // El fichero manda cuando ya tiene datos: es lo que comparten dev y la app
    // compilada. Si no existe todavía (primer arranque tras actualizar), se sube
    // lo que hubiera en `localStorage` para que el portable también lo vea.
    if (diskImports) {
      const imports = normalizeImports(diskImports);
      writeLocal(IMPORTS_KEY, imports);
      set({ imports, catalog: buildCatalog(imports, get().remoteEntries) });
      void get().refreshRows(true);
    } else if (get().imports.length > 0) {
      saveLibrary("imports", get().imports);
    }

    if (diskContinue) {
      writeLocal(CONTINUE_KEY, diskContinue);
      set({ continueList: diskContinue });
    } else if (get().continueList.length > 0) {
      saveLibrary("continue", get().continueList);
    }

    if (diskWatchlist) {
      writeLocal(WATCHLIST_KEY, diskWatchlist);
      set({ watchlist: diskWatchlist });
    } else if (get().watchlist.length > 0) {
      saveLibrary("watchlist", get().watchlist);
    }
  },

  hydrate: () => {
    const imports = readImports();
    set({
      continueList: readList<ContinueEntry>(CONTINUE_KEY),
      watchlist: readList<SavedItem>(WATCHLIST_KEY),
      imports,
      catalog: buildCatalog(imports, get().remoteEntries),
    });
    void get().refreshRows();
    // La copia de `localStorage` es solo caché: el fichero puede tener más.
    void get().syncLibrary();
  },
}));

// ---------------------------------------------------------------------------
// Acciones que tocan libmpv
// ---------------------------------------------------------------------------

/** Detiene mpv y vuelve al catálogo. */
let playbackStopHook: (() => void) | null = null;

/** El scrobble de Trakt se registra aquí para no importar el servicio desde el store. */
export function setPlaybackStopHook(hook: () => void): void {
  playbackStopHook = hook;
}

export async function backToHome(): Promise<void> {
  const player = usePlayerStore.getState();
  useCatalogStore.getState().recordProgress(player.timePos, player.duration);
  playbackStopHook?.();
  player.closePanels();
  player.clearSource();
  usePlayerStore.setState({ pendingSeek: null, error: null, status: null });
  useCatalogStore.getState().endPlayback();

  if (!tauriAvailable()) return;
  try {
    await invoke("player_stop");
  } catch {
    /* mpv ya estaba parado */
  }
}

/** Reproduce una fuente del catálogo y salta al reproductor. */
export async function playStream(item: CatalogItem, source: CatalogSource, resumeAt?: number): Promise<void> {
  const player = usePlayerStore.getState();

  if (source.uri.startsWith("demo:")) {
    player.setStatus(null);
    useCatalogStore.getState().setNotice(DEMO_HINT);
    return;
  }

  const catalog = useCatalogStore.getState();
  catalog.beginPlayback(item, source);
  const queuedRatio = usePlayerStore.getState().pendingRatio;
  player.clearSource();
  usePlayerStore.setState({
    error: null,
    status: null,
    pendingSeek: resumeAt && resumeAt > 5 ? resumeAt : null,
    pendingRatio: queuedRatio && queuedRatio > 0.02 && queuedRatio < 0.96 ? queuedRatio : null,
  });

  // Menú de calidad del OSD: si la ficha no dejó alternativas para este
  // episodio (p. ej. «continuar viendo»), al menos las del catálogo.
  const altKey = qualityKey(item.key, source.season, source.episode);
  if (usePlayerStore.getState().alternativesKey !== altKey) {
    usePlayerStore.getState().setAlternatives(
      qualityAlternatives({
        catalog: sourcesFor(item.tmdbId, catalog.catalog),
        candidates: [],
        season: source.season,
        episode: source.episode,
      }),
      altKey,
    );
  }

  // El título que ve mpv (y el OSD si no hay ficha) identifica el episodio.
  const title =
    source.season && source.episode
      ? `${item.title} · T${source.season}E${source.episode}`
      : item.title;
  const ok = await loadSource(source.uri, { title, openDialogOnError: false });
  if (!ok) {
    // Volvemos al catálogo sin perder el motivo: si no, el fallo desaparece
    // en silencio y parece que el reproductor se quedó colgado.
    const reason = usePlayerStore.getState().error;
    await backToHome();
    if (reason) {
      usePlayerStore.getState().setError(reason);
      catalog.setNotice(reason);
    }
  }
}

/** Siguiente episodio del catálogo (misma temporada o la siguiente). */
export function nextEpisodeOf(playback: Playback | null): CatalogSource | null {
  if (!playback || playback.item.kind !== "tv") return null;
  const { item, source } = playback;
  if (!source.season || !source.episode) return null;

  const episodes = sourcesFor(item.tmdbId, useCatalogStore.getState().catalog).filter(
    (candidate) => candidate.season && candidate.episode,
  );
  const next = [...episodes]
    .sort(
      (a, b) =>
        (a.season ?? 0) - (b.season ?? 0) || (a.episode ?? 0) - (b.episode ?? 0),
    )
    .find(
      (candidate) =>
        (candidate.season ?? 0) > source.season! ||
        (candidate.season === source.season && (candidate.episode ?? 0) > source.episode!),
    );
  if (!next) return null;

  // Si hay varias fuentes del mismo episodio, la de más calidad.
  const group = episodes.filter(
    (candidate) => candidate.season === next.season && candidate.episode === next.episode,
  );
  return bestSource(group) ?? next;
}

/** Reproduce el siguiente episodio de la serie en curso. */
export async function playNextEpisode(): Promise<boolean> {
  const next = await import("../lib/upNext");
  return next.playNextEpisode();
}

/** Abre el capítulo guardado en el segundo exacto. Sin fuente reproducible, abre la ficha. */
export async function resumeContinue(entry: ContinueEntry): Promise<void> {
  const item = itemOfSaved(entry);
  const catalog = useCatalogStore.getState();
  let source = entry.source && !entry.source.uri.startsWith("demo:") ? entry.source : undefined;
  if (entry.season && entry.episode) {
    const stable = sourcesFor(item.tmdbId, catalog.catalog).find(
      (candidate) =>
        candidate.season === entry.season &&
        candidate.episode === entry.episode &&
        !candidate.uri.startsWith("demo:"),
    );
    if (stable && (!source || source.uri.startsWith("http"))) source = stable;
  }
  if (!source) {
    catalog.openDetail(item);
    return;
  }
  const seconds = entry.lastPosition > 5 ? entry.lastPosition : undefined;
  if (!seconds && entry.resumeRatio && entry.resumeRatio > 0.02 && entry.resumeRatio < 0.96) {
    usePlayerStore.setState({ pendingRatio: entry.resumeRatio });
  }
  await playStream(item, source, seconds);
}

/**
 * Reproduce una URL o magnet escrito a mano ("Reproducir enlace / Magnet").
 *
 * No hay ficha de catálogo, así que el OSD usa el nombre que reporta mpv. El
 * diálogo se queda abierto mientras se desbloquea el enlace para poder mostrar
 * el progreso; solo se cierra cuando libmpv acepta el contenido.
 */
export async function playManualSource(uri: string): Promise<boolean> {
  const player = usePlayerStore.getState();
  player.clearSource();
  usePlayerStore.setState({ error: null, status: null, pendingSeek: null });

  const ok = await loadSource(uri, { openDialogOnError: true, keepDialogOpen: true });
  if (!ok) return false;

  usePlayerStore.getState().setInputOpen(false);
  useCatalogStore.getState().beginManualPlayback();
  return true;
}

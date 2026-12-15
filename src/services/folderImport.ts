/**
 * Importación de carpetas compartidas (1Fichier y MediaFire).
 *
 * La descarga y el parseo corren en Rust (`import_folder`): 1Fichier se lee de
 * su HTML y MediaFire de su API JSON (`folder/get_content`). Aquí solo se
 * convierte el resultado a las fuentes del catálogo (`CatalogSource`), con la
 * calidad/HDR/audio ya detectados por el backend.
 *
 * `kind` decide qué se importa:
 * - `series`: se exige numeración (`S01E01`, `1x01`, `01-…`) y se agrupa por
 *   temporada.
 * - `movies`: cada vídeo es una fuente suelta y **no hace falta numeración**.
 *
 * Una carpeta raíz de MediaFire suele tener una subcarpeta por temporada: en
 * ese caso `subfolders` trae la lista para que el usuario elija cuál importar.
 */

import { invoke } from "@tauri-apps/api/core";
import {
  audioOf,
  hdrOf,
  qualityOf,
  type CatalogSource,
} from "../data/catalogSources";
import { tauriAvailable } from "../lib/tauri";

/** Qué se importa de la carpeta. Coincide con `MediaKind` en Rust. */
export type ImportKind = "series" | "movies";

/** Un archivo de vídeo tal cual lo devuelve Rust (`MediaFile` con camelCase). */
export interface ImportedFile {
  /** Nombre del archivo en la carpeta. */
  name: string;
  /** Página de descarga del hoster (1fichier o mediafire). */
  url: string;
  sizeBytes: number;
  sizeLabel: string;
  /** "2160p", "1080p"… vacío si el nombre no lo declara. */
  quality: string;
  hdr: string;
  audio: string;
  language: string;
}

/** Un episodio: un `ImportedFile` + temporada y episodio. */
export interface ImportedEpisode extends ImportedFile {
  season: number;
  episode: number;
}

/** Subcarpeta que el usuario puede elegir importar (temporadas de MediaFire). */
export interface ImportedSubfolder {
  folderKey: string;
  name: string;
  fileCount: number;
  /** URL normalizada, lista para volver a llamar a `importFolder`. */
  url: string;
}

/** Resultado completo del import (BTreeMap → objeto con claves "1", "2"…). */
export interface ImportedFolder {
  url: string;
  /** `1fichier` o `mediafire`. */
  site: string;
  /** `series` o `movies`: lo que se importó. */
  kind: ImportKind;
  tmdbId: number;
  /** Episodios por temporada; vacío en modo películas. */
  seasons: Record<string, ImportedEpisode[]>;
  /** Películas sueltas; vacío en modo serie. */
  files: ImportedFile[];
  total: number;
  skipped: number;
  /** Subcarpetas de la raíz cuando no había archivos directos (MediaFire). */
  subfolders: ImportedSubfolder[];
}

export async function importFolder(
  url: string,
  tmdbId: number,
  kind: ImportKind = "series",
): Promise<ImportedFolder> {
  if (!tauriAvailable()) {
    throw new Error("La importación de carpetas solo está disponible dentro de la app");
  }
  return invoke<ImportedFolder>("import_folder", { url, tmdbId, kind });
}

/** Tipo de entrada del catálogo que corresponde a lo importado. */
export const mediaTypeOf = (folder: ImportedFolder): "movie" | "tv" =>
  folder.kind === "movies" ? "movie" : "tv";

/** Nombre de archivo sin extensión, para la etiqueta de la fuente. */
function stem(name: string): string {
  return name.replace(/\.(mkv|mp4|m4v|avi|ts|m2ts|mts|webm|mov|wmv|flv|mpg|mpeg)$/i, "");
}

/** Un archivo de la carpeta como fuente del catálogo. */
function sourceOf(
  file: ImportedFile,
  id: string,
  episode?: { season: number; episode: number },
): CatalogSource {
  return {
    id,
    label: stem(file.name),
    quality: qualityOf(file.quality),
    hdr: hdrOf(file.hdr),
    audio: audioOf(file.language || file.audio),
    audioCodec: file.audio && file.audio !== "—" ? file.audio : undefined,
    size: file.sizeLabel || "—",
    uri: file.url,
    season: episode?.season,
    episode: episode?.episode,
  };
}

/** Aplana el import a las fuentes del catálogo (episodios o películas). */
export function sourcesFromFolder(folder: ImportedFolder): CatalogSource[] {
  const prefix = folder.site === "mediafire" ? "mf" : "1f";

  if (folder.kind === "movies") {
    // Sin numeración: cada vídeo es una fuente de la película.
    return folder.files.map((file, index) =>
      sourceOf(file, `${prefix}-m-${folder.tmdbId}-${index}`),
    );
  }

  const sources: CatalogSource[] = [];
  for (const [seasonKey, episodes] of Object.entries(folder.seasons)) {
    for (const [index, episode] of episodes.entries()) {
      const season = Number(seasonKey) || episode.season || 1;
      sources.push(
        sourceOf(episode, `${prefix}-${folder.tmdbId}-s${season}e${episode.episode}-${index}`, {
          season,
          episode: episode.episode,
        }),
      );
    }
  }
  return sources.sort(
    (a, b) => (a.season ?? 0) - (b.season ?? 0) || (a.episode ?? 0) - (b.episode ?? 0),
  );
}

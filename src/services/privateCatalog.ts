/**
 * Alta de una fuente verificada en el catálogo privado (`library/imports.json`).
 *
 * El esquema es el de siempre —`tmdbId`, `mediaType`, `title`, `sources`…— con
 * los metadatos TMDB añadidos en la misma entrada. Rust fusiona la fuente y
 * descarta duplicados (mismo `infoHash`/`uri` o misma calidad del episodio),
 * así que el webview solo tiene que reemplazar su lista con `entries`.
 */

import { invoke } from "@tauri-apps/api/core";
import type { CatalogSource } from "../data/catalogSources";
import type { ImportedEntry } from "../store/catalogStore";
import { tauriAvailable } from "../lib/tauri";

/** Fuente del catálogo + hash (para no duplicar el mismo torrent). */
export interface VerifiedSource extends CatalogSource {
  infoHash?: string;
}

/** Metadatos TMDB que se guardan con la entrada. */
export interface EsCatalogMeta {
  tmdbId: number;
  mediaType: "movie" | "tv";
  title: string;
  year?: string;
  poster?: string | null;
  backdrop?: string | null;
  overview?: string;
  rating?: number;
  imdbId?: string;
}

export interface PrivateCatalogInput extends EsCatalogMeta {
  source: VerifiedSource;
}

export interface PrivateCatalogResult {
  added: boolean;
  message: string;
  /** Catálogo completo ya actualizado. */
  entries: ImportedEntry[];
}

export async function addToPrivateCatalog(
  input: PrivateCatalogInput,
): Promise<PrivateCatalogResult> {
  if (!tauriAvailable()) {
    throw new Error("Añadir al catálogo solo está disponible dentro de la app");
  }
  return invoke<PrivateCatalogResult>("add_to_private_catalog", { entry: input });
}

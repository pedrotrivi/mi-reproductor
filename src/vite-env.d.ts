/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** Token v4 (JWT) o key v3 de TMDB. Se lee del `.env` de la raíz del repo. */
  readonly VITE_TMDB_API_KEY?: string;
  /** Alias que ya existía en el `.env`. */
  readonly TMDB_API_KEY?: string;
  /** URL o ruta de un catálogo JSON que se carga al arrancar. */
  readonly VITE_CATALOG_URL?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}

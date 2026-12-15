/**
 * Credenciales de un catálogo privado (Supabase / PostgREST).
 *
 * Los valores van al Administrador de credenciales de Windows a través de Rust:
 * `catalog_set_auth` los guarda y `catalog_auth_status` solo devuelve si existen
 * y una máscara. La URL del catálogo se carga siempre desde el backend, así que
 * la `apikey` y el token nunca pasan por el webview ni por `settings.json`.
 */

import { invoke } from "@tauri-apps/api/core";
import { tauriAvailable } from "../lib/tauri";

export interface CatalogSecretStatus {
  configured: boolean;
  /** `keyring` = guardado en este PC, `env` = solo desarrollo (.env). */
  source: "keyring" | "env" | null;
  masked: string | null;
}

export interface CatalogAuthStatus {
  apikey: CatalogSecretStatus;
  token: CatalogSecretStatus;
}

const empty = (): CatalogSecretStatus => ({ configured: false, source: null, masked: null });

export async function catalogAuthStatus(profileId: string): Promise<CatalogAuthStatus> {
  if (!tauriAvailable()) return { apikey: empty(), token: empty() };
  try {
    return await invoke<CatalogAuthStatus>("catalog_auth_status", { profileId });
  } catch {
    // Un perfil recién borrado ya no existe en Rust: se muestra sin credenciales.
    return { apikey: empty(), token: empty() };
  }
}

/**
 * Guarda una o ambas credenciales. Un texto vacío borra la que se envíe;
 * `undefined` deja la existente intacta.
 */
export async function setCatalogAuth(
  profileId: string,
  values: { apikey?: string; token?: string },
): Promise<CatalogAuthStatus> {
  if (!tauriAvailable()) {
    throw new Error("Abre la app con npm run tauri dev para guardar credenciales.");
  }
  return invoke<CatalogAuthStatus>("catalog_set_auth", {
    profileId,
    apikey: values.apikey,
    token: values.token,
  });
}

/** ¿Este catálogo necesita credenciales para leerse? */
export const hasCredentials = (status: CatalogAuthStatus | undefined): boolean =>
  status?.apikey.configured === true || status?.token.configured === true;

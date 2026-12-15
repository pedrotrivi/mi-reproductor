/**
 * Enlaces de hosters (1fichier, Mega, Rapidgator…) desbloqueados con AllDebrid.
 *
 * La llamada a AllDebrid ocurre en Rust (`resolve_debrid_link`): la API key sale
 * del Credential Manager y nunca llega al webview. Si el hoster no está
 * soportado, Rust responde `resolved: false` y la UI reproduce la URL tal cual.
 */

import { invoke } from "@tauri-apps/api/core";
import { tauriAvailable } from "../lib/tauri";

export type LinkKind = "empty" | "magnet" | "hoster" | "direct";

/** Respuesta de `detect_link_kind`: la clasificación la decide Rust. */
export interface LinkProbe {
  kind: LinkKind;
  /** Nombre corto del hoster (`1fichier`, `rapidgator`…) si `kind === "hoster"`. */
  hoster: string | null;
}

export const isMagnetUrl = (value: string): boolean => /^magnet:/i.test(value.trim());

export const isHttpUrl = (value: string): boolean => /^https?:\/\//i.test(value.trim());

export type ResolvedRelease = {
  filename: string;
  sizeBytes: number;
  sizeLabel: string;
  tier: "4k" | "1080p" | "720p" | "sd";
  resolution: string;
  hdr: string[];
  audio: string[];
  audioLabel: string;
  language: "castellano" | "dual" | "latino" | "vo";
  languageLabel: string;
};

export interface ResolvedLink {
  resolved: boolean;
  url?: string;
  host?: string;
  filename?: string;
  sizeBytes?: number;
  sizeLabel?: string;
  summary?: string;
  streams?: string[];
  release?: ResolvedRelease;
  note?: string;
}

/**
 * Qué contiene la caja de texto, para avisar antes de reproducir.
 *
 * La lista de hosters vive solo en Rust (`debrid::HOSTER_PAGES`): aquí no se
 * duplica. Fuera de la app (navegador de desarrollo) no hay backend, así que
 * solo se distinguen vacío, magnet y directo.
 */
export async function detectLinkKind(value: string): Promise<LinkProbe> {
  const text = value.trim();
  if (!text) return { kind: "empty", hoster: null };
  if (isMagnetUrl(text)) return { kind: "magnet", hoster: null };
  if (!isHttpUrl(text) || !tauriAvailable()) return { kind: "direct", hoster: null };
  try {
    return await invoke<LinkProbe>("detect_link_kind", { url: text });
  } catch {
    return { kind: "direct", hoster: null };
  }
}

export async function resolveDebridLink(url: string): Promise<ResolvedLink> {
  if (!tauriAvailable()) {
    throw new Error("Los enlaces de hosters solo están disponibles dentro de la app");
  }
  return invoke<ResolvedLink>("resolve_debrid_link", { url });
}
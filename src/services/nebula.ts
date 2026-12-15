import { invoke } from "@tauri-apps/api/core";
import { errorMessage, tauriAvailable } from "../lib/tauri";

export interface NebulaRefreshResult {
  message: string;
  updated: boolean;
  movies: number;
  series: number;
  links: number;
}

export interface NebulaResolveResult {
  url: string;
  filename?: string | null;
}

export function isNebulaRef(value: string): boolean {
  return value.trim().toLowerCase().startsWith("nebula://");
}

export async function refreshNebulaCatalog(exportOnly = false): Promise<NebulaRefreshResult> {
  if (!tauriAvailable()) {
    throw new Error("Nebula solo está disponible en la app de escritorio");
  }
  return invoke<NebulaRefreshResult>("nebula_refresh_catalog", { exportOnly });
}

export async function nebulaTitleSources(tmdbId: number): Promise<string> {
  if (!tauriAvailable()) return '{"entries":[]}';
  return invoke<string>("nebula_title_sources", { tmdbId });
}

export async function resolveNebulaUri(uri: string): Promise<NebulaResolveResult> {
  if (!tauriAvailable()) {
    throw new Error("Nebula solo está disponible en la app de escritorio");
  }
  try {
    return await invoke<NebulaResolveResult>("nebula_resolve_uri", { uri: uri.trim() });
  } catch (error) {
    throw new Error(errorMessage(error, "no pude resolver el enlace Nebula"));
  }
}
/**
 * Nube y cola de descargas Debrid (TorBox y AllDebrid).
 *
 * Todo ocurre en Rust (`list_debrid_downloads`, `resolve_debrid_cloud_item` y
 * `delete_debrid_cloud_item`): las API keys salen del Credential Manager de
 * Windows y nunca llegan al webview. El backend normaliza TorBox (torrents +
 * usenet) y AllDebrid (magnets) a una misma estructura `DebridDownloadItem`.
 */

import { invoke } from "@tauri-apps/api/core";
import { tauriAvailable } from "../lib/tauri";

export type DebridProvider = "TorBox" | "AllDebrid";
export type DebridKind = "torrent" | "usenet";

export interface DebridCloudFile {
  id: string;
  name: string;
  size: number;
}

export interface DebridDownloadItem {
  id: string;
  provider: DebridProvider;
  kind: DebridKind;
  /** Hash del torrent, si lo hay: sirve para guardar un magnet estable. */
  infoHash?: string;
  name: string;
  sizeBytes: number;
  /** 0.0 a 100.0. */
  progress: number;
  speedBytesSec: number;
  status: "downloading" | "ready" | "error";
  statusLabel: string;
  files: DebridCloudFile[];
}

export interface DebridDownloadsReport {
  items: DebridDownloadItem[];
  warnings: string[];
}

/** Lista unificada de la nube de los proveedores conectados. */
export async function listDebridDownloads(): Promise<DebridDownloadsReport> {
  if (!tauriAvailable()) return { items: [], warnings: [] };
  return invoke<DebridDownloadsReport>("list_debrid_downloads");
}

/** Enlace directo de un elemento de la nube, listo para `mpv`. */
export async function resolveDebridCloudItem(
  provider: DebridProvider,
  kind: DebridKind,
  itemId: string,
  fileId?: string,
): Promise<string> {
  if (!tauriAvailable()) throw new Error("La nube solo está disponible dentro de la app");
  const result = await invoke<{ url: string }>("resolve_debrid_cloud_item", {
    provider,
    kind,
    itemId,
    fileId: fileId ?? null,
  });
  return result.url;
}

/** Borra un elemento de la nube del proveedor indicado. */
export async function deleteDebridCloudItem(
  provider: DebridProvider,
  kind: DebridKind,
  itemId: string,
): Promise<void> {
  if (!tauriAvailable()) throw new Error("La nube solo está disponible dentro de la app");
  await invoke("delete_debrid_cloud_item", { provider, kind, itemId });
}

/** Proveedor visible en las insignias: TorBox News para usenet. */
export function providerLabel(item: DebridDownloadItem): string {
  if (item.provider === "TorBox" && item.kind === "usenet") return "TorBox News";
  return item.provider;
}

export function formatBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return "—";
  const gb = bytes / 1024 ** 3;
  if (gb >= 1) return `${gb.toFixed(gb >= 10 ? 1 : 2)} GB`;
  const mb = bytes / 1024 ** 2;
  if (mb >= 1) return `${mb.toFixed(mb >= 10 ? 1 : 2)} MB`;
  const kb = bytes / 1024;
  return `${kb.toFixed(0)} KB`;
}

export function formatSpeed(bytesPerSec: number): string {
  if (!bytesPerSec || bytesPerSec <= 0) return "";
  return `${formatBytes(bytesPerSec)}/s`;
}

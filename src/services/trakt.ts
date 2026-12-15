import { invoke } from "@tauri-apps/api/core";
import { tauriAvailable } from "../lib/tauri";
import { useCatalogStore } from "../store/catalogStore";
import { usePlayerStore } from "../store/playerStore";
import { useSettingsStore } from "../store/settingsStore";

export interface TraktProgress {
  tmdbId: number;
  kind: string;
  title: string;
  year: string;
  season?: number;
  episode?: number;
  /** 0..1 */
  progress: number;
  pausedAt: string;
}

function connected(): boolean {
  const state = useSettingsStore.getState();
  const trakt = state.settings.services.trakt;
  return Boolean(
    state.loaded &&
      tauriAvailable() &&
      trakt?.enabled &&
      trakt.clientId.trim() &&
      state.secrets.trakt?.configured,
  );
}

/** Baja el “seguir viendo” de Trakt y lo mezcla con el local (gana el más reciente). */
export async function pullTrakt(): Promise<void> {
  if (!connected()) return;
  try {
    const rows = await invoke<TraktProgress[]>("trakt_playback");
    if (rows.length > 0) useCatalogStore.getState().mergeTrakt(rows);
  } catch {
    /* sin red o token caducado: el progreso local sigue valiendo */
  }
}

/** `start` al entrar, `pause` cada medio minuto y al salir, `stop` a partir del 80 %. */
export async function scrobbleCurrent(action: "start" | "pause" | "stop"): Promise<void> {
  if (!connected()) return;
  const playback = useCatalogStore.getState().playback;
  const player = usePlayerStore.getState();
  if (!playback || playback.item.kind === "collection") return;
  if (playback.item.kind === "tv" && (!playback.source.season || !playback.source.episode)) return;
  if (!player.duration || player.duration < 8) return;
  const progress = Math.min(99.9, Math.max(0, (player.timePos / player.duration) * 100));
  try {
    await invoke("trakt_scrobble", {
      item: {
        action,
        tmdbId: playback.item.tmdbId,
        kind: playback.item.kind === "tv" ? "tv" : "movie",
        season: playback.source.season ?? null,
        episode: playback.source.episode ?? null,
        progress,
      },
    });
  } catch {
    /* Trakt es complemento: un fallo no corta la reproducción */
  }
}

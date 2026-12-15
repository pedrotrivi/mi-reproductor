import { useEffect } from "react";
import { watchForUpNext } from "../lib/upNext";
import { applySavedTracks, syncTrackPrefs } from "../lib/trackPrefs";
import { setPlaybackStopHook, useCatalogStore } from "../store/catalogStore";
import { usePlayerStore } from "../store/playerStore";
import { useSettingsStore } from "../store/settingsStore";
import { pullTrakt, scrobbleCurrent } from "../services/trakt";

/**
 * Progreso exacto, auto-avance, pistas por serie y scrobble de Trakt.
 * Sustituye al intervalo suelto de “continuar viendo”.
 */
export function usePlaybackSession(): void {
  const loaded = useSettingsStore((state) => state.loaded);

  useEffect(() => {
    if (!loaded) return;
    void syncTrackPrefs();
    void pullTrakt();
  }, [loaded]);

  useEffect(() => {
    setPlaybackStopHook(() => {
      void scrobbleCurrent("pause");
    });
    let lastSave = 0;
    let lastScrobble = 0;
    let lastTracks = "";
    let startedFor = "";
    return usePlayerStore.subscribe((state) => {
      const catalog = useCatalogStore.getState();
      if (catalog.activeView === "player" && state.duration >= 8) {
        const now = Date.now();
        if (now - lastSave >= 4000) {
          lastSave = now;
          catalog.recordProgress(state.timePos, state.duration);
        }
        const playback = catalog.playback;
        const key = playback
          ? `${playback.item.tmdbId}:${playback.source.season ?? 0}:${playback.source.episode ?? 0}`
          : "";
        if (key && key !== startedFor && state.timePos > 5) {
          startedFor = key;
          void scrobbleCurrent("start");
        }
        if (now - lastScrobble >= 30000) {
          lastScrobble = now;
          void scrobbleCurrent(state.timePos / state.duration >= 0.8 ? "stop" : "pause");
        }
        watchForUpNext(state.timePos, state.duration, state.paused, state.ended);
      }
      const stamp = `${state.filename}|${state.audioTracks.map((track) => `${track.id}${track.selected ? "*" : ""}`).join(",")}|${state.subtitleTracks.map((track) => `${track.id}${track.selected ? "*" : ""}`).join(",")}`;
      if (stamp !== lastTracks) {
        lastTracks = stamp;
        void applySavedTracks();
      }
    });
  }, []);
}

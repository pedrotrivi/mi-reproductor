/**
 * Cambio de resolución sin salir del reproductor.
 *
 * Guarda el segundo exacto y las pistas elegidas, resuelve el enlace de la
 * resolución nueva en TorBox/AllDebrid y carga el vídeo saltando al mismo
 * punto. La restauración de pistas la hace `applyTracks` con `pendingTracks`.
 */

import { resolveSource } from "../services/discover";
import { playStream, useCatalogStore } from "../store/catalogStore";
import { loadSource, usePlayerStore } from "../store/playerStore";
import { sourceOfCandidate } from "./candidateSource";
import type { QualityChoice } from "./quality";
import { errorMessage } from "./tauri";

/** Segundos por debajo de los cuales no merece la pena reanudar. */
const MIN_RESUME = 3;

export async function switchToAlternative(choice: QualityChoice): Promise<boolean> {
  const player = usePlayerStore.getState();
  const playback = useCatalogStore.getState().playback;
  const savedTime = player.timePos;
  const audioTrack = player.audioTracks.find((track) => track.selected) ?? null;
  const subTrack = player.subtitleTracks.find((track) => track.selected) ?? null;

  usePlayerStore.setState({
    qualityMenuOpen: false,
    pendingTracks: {
      audio: audioTrack ? { lang: audioTrack.lang, codec: audioTrack.codec } : null,
      sub: subTrack ? { lang: subTrack.lang, codec: subTrack.codec } : null,
    },
  });

  let source = choice.source;
  if (!source && choice.candidate) {
    const candidate = choice.candidate;
    const season = playback?.source.season;
    const episode = playback?.source.episode;
    if (candidate.directUrl) {
      source = sourceOfCandidate(candidate, candidate.directUrl, {
        season,
        episode,
        idPrefix: "direct",
      });
    } else {
      usePlayerStore.getState().setStatus("Resolviendo la nueva calidad…");
      try {
        const resolved = await resolveSource(candidate.infoHash, true, {
          season,
          episode,
          sourceType: candidate.sourceType,
          nzbUrl: candidate.nzbUrl,
        });
        source = sourceOfCandidate(candidate, resolved.url, {
          season,
          episode,
          size: resolved.sizeLabel,
        });
      } catch (reason) {
        usePlayerStore.getState().setStatus(null);
        usePlayerStore.getState().setError(errorMessage(reason, "no pude resolver esa calidad"));
        return false;
      }
      usePlayerStore.getState().setStatus(null);
    }
  }
  if (!source) return false;

  const resume = savedTime > MIN_RESUME ? savedTime : undefined;
  if (playback) {
    // `playStream` lleva el segundo a `pendingSeek`: mpv/Media3 salta en cuanto
    // conoce la duración, igual que al reanudar «continuar viendo».
    await playStream(playback.item, source, resume);
    return true;
  }

  // Reproducción manual (sin ficha): no hay episodio ni historial que apuntar.
  usePlayerStore.setState({ pendingSeek: resume ?? null });
  return loadSource(source.uri);
}

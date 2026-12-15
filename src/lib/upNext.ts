import { create } from "zustand";
import type { CatalogSource } from "../data/catalogSources";
import { sourcesFor } from "../data/catalogSources";
import { discoverSources, resolveSource, type SourceCandidate } from "../services/discover";
import { loadSeasonList } from "../services/tmdb";
import { playStream, useCatalogStore, type Playback } from "../store/catalogStore";
import { usePlayerStore } from "../store/playerStore";

/** Créditos: por debajo de este margen se busca y se lanza el siguiente. */
export const UP_NEXT_LEAD_SEC = 40;

interface Cue {
  label: string;
  secondsLeft: number;
  busy: boolean;
}

export const useUpNextStore = create<{ cue: Cue | null }>(() => ({ cue: null }));

const cancelled = new Set<string>();
let running = false;
let holdKey = "";
let holdUntil = 0;

function episodeKey(playback: Playback): string {
  const { item, source } = playback;
  return `${item.tmdbId}:${source.season ?? 0}:${source.episode ?? 0}:${source.id}`;
}

function noteIdentity(key: string): boolean {
  if (key !== holdKey) {
    holdKey = key;
    holdUntil = Date.now() + 4000;
  }
  return Date.now() < holdUntil;
}

export function cancelUpNext(): void {
  const playback = useCatalogStore.getState().playback;
  if (playback) cancelled.add(episodeKey(playback));
  running = false;
  useUpNextStore.setState({ cue: null });
}

function rank(quality: string): number {
  const text = quality.toLowerCase();
  if (text.includes("remux") && (text.includes("2160") || text.includes("4k"))) return 4;
  if (text.includes("2160") || text.includes("4k")) return 3;
  if (text.includes("1080")) return 2;
  if (text.includes("720")) return 1;
  return 0;
}

function spanishAudio(audio: string): boolean {
  const text = audio.toLowerCase();
  return text.includes("castellano") || text.includes("dual") || text.includes("multi") || text === "es";
}

function asQuality(quality: string): CatalogSource["quality"] {
  const text = quality.toLowerCase();
  if (text.includes("remux")) return "4K Remux";
  if (text.includes("2160") || text.includes("4k")) return "2160p";
  if (text.includes("1080")) return "1080p";
  if (text.includes("720")) return "720p";
  return "SD";
}

function asAudio(audio: string): CatalogSource["audio"] {
  switch (audio) {
    case "ES":
      return "Castellano 5.1";
    case "LAT":
      return "Latino 5.1";
    case "MULTI":
      return "Multi";
    default:
      return "VO";
  }
}

function asHdr(title: string): CatalogSource["hdr"] {
  const text = title.toLowerCase();
  if (text.includes("dolby vision") || text.includes("dovi") || /\bdv\b/.test(text)) return "Dolby Vision";
  if (text.includes("hdr")) return "HDR10";
  return "SDR";
}

async function slotAfter(tmdbId: number, season: number, episode: number): Promise<{ season: number; episode: number } | null> {
  const nextEpisode = episode + 1;
  const seasons = await loadSeasonList(tmdbId);
  const current = seasons.find((entry) => entry.seasonNumber === season);
  if (!current) return { season, episode: nextEpisode };
  if (nextEpisode <= current.episodeCount) return { season, episode: nextEpisode };
  const following = seasons.find((entry) => entry.seasonNumber > season);
  if (!following) return null;
  return { season: following.seasonNumber, episode: 1 };
}

function catalogMatch(playback: Playback, season: number, episode: number): CatalogSource | null {
  const sources = sourcesFor(playback.item.tmdbId, useCatalogStore.getState().catalog);
  const exact = sources.filter(
    (source) =>
      source.season === season &&
      source.episode === episode &&
      !source.uri.startsWith("demo:") &&
      spanishAudio(source.audio),
  );
  if (exact.length === 0) return null;
  const target = rank(playback.source.quality);
  return [...exact].sort((a, b) => {
    const distance = Math.abs(rank(a.quality) - target) - Math.abs(rank(b.quality) - target);
    if (distance !== 0) return distance;
    return rank(b.quality) - rank(a.quality);
  })[0];
}

function pickCandidate(candidates: SourceCandidate[], quality: string): SourceCandidate | null {
  const spanish = candidates.filter((candidate) => candidate.audio === "ES" || candidate.audio === "MULTI");
  const cached = spanish.filter((candidate) => candidate.cached);
  const pool = cached.length > 0 ? cached : spanish.filter((candidate) => candidate.cached);
  if (pool.length === 0) return null;
  const target = rank(quality);
  return [...pool].sort((a, b) => {
    const distance = Math.abs(rank(a.quality) - target) - Math.abs(rank(b.quality) - target);
    if (distance !== 0) return distance;
    return rank(b.quality) - rank(a.quality);
  })[0];
}

async function sourceForSlot(playback: Playback, season: number, episode: number): Promise<CatalogSource | null> {
  const local = catalogMatch(playback, season, episode);
  if (local) return local;

  const year = Number.parseInt(playback.item.year, 10);
  const report = await discoverSources({
    query: playback.item.title,
    year: Number.isFinite(year) ? year : undefined,
    kind: "tv",
    season,
    episode,
    audio: "castellano",
    limit: 16,
  });
  const candidate = pickCandidate(report.candidates, playback.source.quality);
  if (!candidate) return null;
  if (candidate.directUrl) {
    return {
      id: `direct-${candidate.directUrl}`,
      label: candidate.title,
      quality: asQuality(candidate.quality),
      hdr: asHdr(candidate.title),
      audio: asAudio(candidate.audio),
      size: candidate.size,
      uri: candidate.directUrl,
      season,
      episode,
    };
  }
  const target = {
    season,
    episode,
    sourceType: candidate.sourceType,
    nzbUrl: candidate.nzbUrl,
  };
  const resolved = await resolveSource(candidate.infoHash, true, target);
  return {
    id: `torbox-${candidate.infoHash}`,
    label: candidate.title,
    quality: asQuality(candidate.quality),
    hdr: asHdr(candidate.title),
    audio: asAudio(candidate.audio),
    size: candidate.size || resolved.sizeLabel,
    uri: resolved.url,
    season,
    episode,
  };
}

async function advance(playback: Playback, manual: boolean): Promise<boolean> {
  const key = episodeKey(playback);
  if (!manual && cancelled.has(key)) return false;
  if (manual) cancelled.delete(key);
  if (running) return false;
  const season = playback.source.season;
  const episode = playback.source.episode;
  if (!season || !episode) return false;

  running = true;
  useUpNextStore.setState({ cue: { label: "Siguiente episodio", secondsLeft: 0, busy: true } });
  usePlayerStore.getState().setStatus("Buscando el siguiente episodio en castellano…");
  try {
    const slot = await slotAfter(playback.item.tmdbId, season, episode);
    if (!slot) {
      useCatalogStore.getState().setNotice("Has llegado al final de la serie.");
      useUpNextStore.setState({ cue: null });
      cancelled.add(key);
      return false;
    }
    useUpNextStore.setState({
      cue: { label: `T${slot.season} E${slot.episode}`, secondsLeft: 0, busy: true },
    });
    const source = await sourceForSlot(playback, slot.season, slot.episode);
    if (!source) {
      const note = `No hay T${slot.season} E${slot.episode} en castellano y en caché.`;
      useCatalogStore.getState().setNotice(note);
      usePlayerStore.getState().setStatus(null);
      useUpNextStore.setState({ cue: null });
      cancelled.add(key);
      return false;
    }
    useUpNextStore.setState({ cue: null });
    await playStream(playback.item, source);
    return true;
  } catch (error) {
    const note = error instanceof Error ? error.message : "no pude buscar el siguiente episodio";
    useCatalogStore.getState().setNotice(note);
    usePlayerStore.getState().setStatus(null);
    useUpNextStore.setState({ cue: null });
    return false;
  } finally {
    running = false;
  }
}

/** Botón «Siguiente episodio»: busca S/E+1 con la misma calidad y audio ES. */
export async function playNextEpisode(): Promise<boolean> {
  const playback = useCatalogStore.getState().playback;
  if (!playback) return false;
  return advance(playback, true);
}

/**
 * Cuando el capítulo entra en los últimos ~40 s (o termina), lanza el siguiente.
 * Los primeros segundos de un archivo nuevo se ignoran: el tick anterior todavía
 * puede traer el final del capítulo que acaba de cerrarse.
 */
export function watchForUpNext(timePos: number, duration: number, paused: boolean, ended: boolean): void {
  const playback = useCatalogStore.getState().playback;
  if (!playback || playback.item.kind !== "tv" || !playback.source.season || !playback.source.episode) {
    useUpNextStore.setState({ cue: null });
    return;
  }
  const key = episodeKey(playback);
  if (noteIdentity(key) || cancelled.has(key) || running) return;
  if (duration < 120 || timePos < 15) {
    useUpNextStore.setState({ cue: null });
    return;
  }
  const remaining = duration - timePos;
  const inWindow = ended || remaining <= UP_NEXT_LEAD_SEC;
  if (!inWindow) {
    useUpNextStore.setState({ cue: null });
    return;
  }
  useUpNextStore.setState({
    cue: {
      label: `T${playback.source.season} E${playback.source.episode + 1}`,
      secondsLeft: Math.max(0, Math.ceil(remaining)),
      busy: false,
    },
  });
  if (paused && !ended) return;
  void advance(playback, false);
}

import type { MediaTrack } from "../store/playerStore";
import { useCatalogStore } from "../store/catalogStore";
import { selectTrack, usePlayerStore } from "../store/playerStore";
import { loadLibrary, saveLibrary, type LibraryKey } from "../services/library";

const STORAGE_KEY = "mi-reproductor.track-prefs.v1";
const LIBRARY_KEY: LibraryKey = "track-prefs";

export interface TrackSignature {
  lang: string;
  title: string;
  forced: boolean;
  channels: number;
  /** Posición en la lista de ese tipo: la “pista 2” si los idiomas coinciden. */
  index: number;
}

export interface SeriesTrackPref {
  tmdbId: number;
  audio: TrackSignature | null;
  /** `null` con `subsOff` = subtítulos apagados. */
  sub: TrackSignature | null;
  subsOff: boolean;
}

const memory = new Map<number, SeriesTrackPref>();
let loaded = false;

function readLocal(): SeriesTrackPref[] {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as unknown;
    return Array.isArray(parsed) ? (parsed as SeriesTrackPref[]) : [];
  } catch {
    return [];
  }
}

function writeAll(list: SeriesTrackPref[]): void {
  memory.clear();
  for (const entry of list) {
    if (entry && Number.isFinite(entry.tmdbId)) memory.set(entry.tmdbId, entry);
  }
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(list));
  } catch {
    /* sin espacio: la copia de disco sigue */
  }
  saveLibrary(LIBRARY_KEY, list);
}

export async function syncTrackPrefs(): Promise<void> {
  const disk = await loadLibrary<SeriesTrackPref>(LIBRARY_KEY);
  if (disk && disk.length > 0) {
    writeAll(disk);
  } else if (readLocal().length > 0) {
    writeAll(readLocal());
  } else {
    writeAll([]);
  }
  loaded = true;
}

function ensureLoaded(): void {
  if (loaded || memory.size > 0) return;
  writeAll(readLocal());
  loaded = true;
}

function signature(track: MediaTrack, index: number): TrackSignature {
  return {
    lang: track.lang,
    title: track.title,
    forced: track.forced,
    channels: track.channels,
    index,
  };
}

/** Guarda la pista que el usuario acaba de elegir para la serie en curso. */
export function rememberSeriesTrack(kind: "audio" | "sub", track: MediaTrack | null): void {
  const playback = useCatalogStore.getState().playback;
  const tmdbId = playback?.item.tmdbId;
  if (!tmdbId || playback.item.kind !== "tv") return;
  ensureLoaded();
  const current = memory.get(tmdbId) ?? { tmdbId, audio: null, sub: null, subsOff: false };
  const player = usePlayerStore.getState();
  if (kind === "audio" && track) {
    const index = player.audioTracks.findIndex((row) => row.id === track.id);
    current.audio = signature(track, Math.max(0, index));
  } else if (track) {
    const index = player.subtitleTracks.findIndex((row) => row.id === track.id);
    current.sub = signature(track, Math.max(0, index));
    current.subsOff = false;
  } else {
    current.sub = null;
    current.subsOff = true;
  }
  memory.set(tmdbId, current);
  writeAll([...memory.values()]);
}

function norm(value: string): string {
  return value.trim().toLowerCase().replaceAll("_", "-");
}

function family(lang: string, title: string): string {
  const text = `${norm(lang)} ${norm(title)}`;
  if (!text.trim()) return "";
  if (/\b(es|spa|castellano|espanol|español|spanish)\b/.test(text) || text.startsWith("es")) return "es";
  if (/\b(en|eng|english)\b/.test(text) || text.startsWith("en")) return "en";
  return norm(lang).slice(0, 2);
}

/** Id de mpv/Media3 que mejor encaja, o `null` si no hay preferencia útil. `-1` apaga subtítulos. */
export function matchTrack(tracks: MediaTrack[], wanted: TrackSignature | null, off = false): number | null {
  if (off) return -1;
  if (!wanted || tracks.length === 0) return null;
  let bestId = tracks[0]?.id ?? null;
  let bestScore = -1;
  tracks.forEach((track, index) => {
    let score = 0;
    const wantedFamily = family(wanted.lang, wanted.title);
    const trackFamily = family(track.lang, track.title);
    if (wantedFamily && trackFamily && wantedFamily === trackFamily) score += 5;
    if (wanted.title.trim() && norm(track.title) === norm(wanted.title)) score += 8;
    if (track.forced === wanted.forced) score += wanted.forced ? 4 : 1;
    if (wanted.channels > 0 && track.channels === wanted.channels) score += 1;
    if (index === wanted.index) score += 2;
    if (score > bestScore) {
      bestScore = score;
      bestId = track.id;
    }
  });
  if (bestScore >= 5) return bestId;
  return tracks[wanted.index]?.id ?? bestId;
}

let applying = false;

/** Aplica la preferencia de esta serie cuando llegan las pistas del capítulo nuevo. */
export async function applySavedTracks(): Promise<void> {
  if (applying) return;
  const playback = useCatalogStore.getState().playback;
  const tmdbId = playback?.item.tmdbId;
  if (!tmdbId || playback.item.kind !== "tv") return;
  ensureLoaded();
  const pref = memory.get(tmdbId);
  if (!pref) return;
  const player = usePlayerStore.getState();
  if (player.audioTracks.length === 0 && player.subtitleTracks.length === 0) return;

  const audioId = matchTrack(player.audioTracks, pref.audio);
  const subId = matchTrack(player.subtitleTracks, pref.sub, pref.subsOff);
  const audioSelected = player.audioTracks.find((track) => track.selected)?.id;
  const subSelected = player.subtitleTracks.find((track) => track.selected)?.id ?? -1;

  applying = true;
  try {
    if (audioId != null && audioId !== audioSelected) await selectTrack("audio", audioId);
    if (subId != null && subId !== subSelected) await selectTrack("sub", subId);
  } finally {
    applying = false;
  }
}

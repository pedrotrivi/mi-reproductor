import type { CatalogSource } from "../data/catalogSources";
import type { SourceCandidate } from "../services/discover";
import {
  bucketRank,
  encodeWeight,
  fitsCap,
  type PlaybackQualityCap,
} from "./quality";

export type AutoplayHit =
  | { kind: "catalog"; source: CatalogSource }
  | { kind: "remote"; candidate: SourceCandidate };

function isHd(quality: string): boolean {
  const text = quality.toLowerCase();
  return text.includes("2160") || text.includes("1080") || text.includes("4k");
}

function isCastellano(audio: string): boolean {
  const text = audio.toLowerCase();
  return (
    text.includes("castellano") ||
    text.includes("español") ||
    text.includes("espanol") ||
    text === "es" ||
    text === "multi"
  );
}

function isCloud(candidate: SourceCandidate): boolean {
  return (candidate.origin ?? "").toLowerCase().includes("cloud");
}

/**
 * Mejor fuente para reproducción rápida.
 *
 * Sin límite: catálogo propio, luego nube personal, luego debrid, y dentro de
 * cada grupo solo audio ES ya en caché en 1080p o 2160p.
 *
 * Con límite (`cap` distinto de `auto`) se admite cualquier resolución que
 * quepa, incluidas 720p y SD, y dentro de la mejor resolución gana el encode
 * más ligero (HEVC/x265/MicroHD) para gastar menos datos.
 */
export function pickAutoplay(input: {
  catalog: CatalogSource[];
  candidates: SourceCandidate[];
  season?: number;
  episode?: number;
  cap?: PlaybackQualityCap;
}): AutoplayHit | null {
  const cap = input.cap ?? "auto";
  const capped = cap !== "auto";

  const catalog = input.catalog.filter((source) => {
    if (source.uri.startsWith("demo:")) return false;
    if (!isCastellano(source.audio)) return false;
    if (!capped && !isHd(source.quality)) return false;
    if (!fitsCap(source.quality, cap)) return false;
    if (input.season && input.episode) {
      return source.season === input.season && source.episode === input.episode;
    }
    return true;
  });
  catalog.sort((a, b) =>
    capped
      ? bucketRank(b.quality) - bucketRank(a.quality) ||
        encodeWeight(a.label) - encodeWeight(b.label)
      : bucketRank(b.quality) - bucketRank(a.quality),
  );
  if (catalog[0]) return { kind: "catalog", source: catalog[0] };

  const match = (cloud: boolean) =>
    input.candidates
      .filter(
        (candidate) =>
          (candidate.audio === "ES" || candidate.audio === "MULTI") &&
          candidate.cached &&
          fitsCap(candidate.quality, cap) &&
          (capped || isHd(candidate.quality)) &&
          isCloud(candidate) === cloud,
      )
      .sort((a, b) =>
        capped
          ? bucketRank(b.quality) - bucketRank(a.quality) || encodeWeight(a.title) - encodeWeight(b.title)
          : a.sizeBytes - b.sizeBytes,
      )[0];

  const fromCloud = match(true);
  if (fromCloud) return { kind: "remote", candidate: fromCloud };
  const fromDebrid = match(false);
  if (fromDebrid) return { kind: "remote", candidate: fromDebrid };
  return null;
}

/**
 * ¿Se queda alguna fuente en castellano bajo el límite?
 *
 * Sirve para explicar el caso «no hay nada en 720p» antes de abrir la lista.
 * Los candidatos de discover no traen temporada/episodio en el tipo, así que
 * para ellos solo se mira idioma y resolución.
 */
export function hasSourceUnderCap(input: {
  catalog: CatalogSource[];
  candidates: SourceCandidate[];
  cap: PlaybackQualityCap;
  season?: number;
  episode?: number;
}): boolean {
  if (input.cap === "auto") return true;
  const inEpisode = (season?: number, episode?: number) => {
    if (!input.season || !input.episode) return true;
    if (!season || !episode) return true;
    return season === input.season && episode === input.episode;
  };
  const catalogHit = input.catalog.some(
    (source) =>
      !source.uri.startsWith("demo:") &&
      isCastellano(source.audio) &&
      fitsCap(source.quality, input.cap) &&
      inEpisode(source.season, source.episode),
  );
  if (catalogHit) return true;
  return input.candidates.some(
    (candidate) =>
      (candidate.audio === "ES" || candidate.audio === "MULTI") &&
      fitsCap(candidate.quality, input.cap),
  );
}

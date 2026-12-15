/**
 * Traducción de un candidato de discover a una fuente del catálogo.
 *
 * El OSD y la ficha necesitan lo mismo (calidad, HDR, audio, episodio), así que
 * el mapeo vive aquí en vez de duplicarse en cada componente.
 */

import type { CatalogSource } from "../data/catalogSources";
import type { SourceCandidate } from "../services/discover";

export const qualityOfCandidate = (quality: string): CatalogSource["quality"] => {
  const text = quality.toLowerCase();
  if (text.includes("2160") || text.includes("4k")) return "2160p";
  if (text.includes("1080")) return "1080p";
  if (text.includes("720")) return "720p";
  return "SD";
};

/** Idioma que detectó el ranking del backend (`ES`/`LAT`/`MULTI`/`VO`). */
export const audioOfCandidate = (audio: string): CatalogSource["audio"] => {
  switch (audio) {
    case "ES":
      return "Castellano 5.1";
    case "LAT":
      return "Latino 5.1";
    case "MULTI":
      return "Multi";
    case "Dual":
      return "Dual";
    default:
      return "VO";
  }
};

/** HDR deducido del nombre del release (TorBox no lo publica aparte). */
export const hdrOfRelease = (release: string): CatalogSource["hdr"] => {
  const text = release.toLowerCase();
  if (/\bdv\b|dolby.?vision|dovi/.test(text)) return "Dolby Vision";
  if (/\bhdr(10)?\b/.test(text)) return "HDR10";
  return "SDR";
};

/**
 * Magnet estable a partir del hash de un torrent.
 *
 * El enlace que devuelve el debrid caduca a las pocas horas; el magnet se
 * vuelve a resolver al reproducir. Se usa al guardar una fuente verificada.
 */
export function magnetOf(hash: string, name?: string): string | null {
  const clean = hash.trim();
  if (!clean) return null;
  const dn = name?.trim();
  return `magnet:?xt=urn:btih:${clean}${dn ? `&dn=${encodeURIComponent(dn)}` : ""}`;
}

/**
 * Fuente reproducible a partir de un candidato ya resuelto (URL directa o
 * enlace del proveedor). `size` cae en el del candidato si el proveedor no lo
 * devuelve.
 */
export function sourceOfCandidate(
  candidate: SourceCandidate,
  url: string,
  options: { season?: number; episode?: number; size?: string; idPrefix?: string } = {},
): CatalogSource {
  return {
    id: `${options.idPrefix ?? "discover"}-${candidate.infoHash || url}`,
    label: candidate.title,
    quality: qualityOfCandidate(candidate.quality),
    hdr: hdrOfRelease(candidate.title),
    audio: audioOfCandidate(candidate.audio),
    size: candidate.size || options.size || "—",
    uri: url,
    season: options.season,
    episode: options.episode,
  };
}

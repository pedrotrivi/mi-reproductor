/**
 * Catálogo local de fuentes reproducibles, indexado por `tmdbId`.
 *
 * Puedes editar este archivo a mano o cargar un JSON remoto/local desde
 * “Mi Lista → Cargar catálogo”. El JSON acepta esta forma:
 *
 * {
 *   "version": 1,
 *   "entries": [
 *     {
 *       "tmdbId": 693134,
 *       "mediaType": "movie",
 *       "title": "Dune: Parte Dos",
 *       "sources": [
 *         {
 *           "label": "Cinecalidad · Remux",
 *           "quality": "4K Remux",
 *           "hdr": "Dolby Vision",
 *           "audio": "Castellano 5.1",
 *           "audioCodec": "TrueHD Atmos",
 *           "size": "62.4 GB",
 *           "uri": "magnet:?xt=urn:btih:..."
 *         }
 *       ]
 *     }
 *   ]
 * }
 *
 * `uri` admite `magnet:` (se resuelve con el debrid conectado: AllDebrid,
 * Real-Debrid o TorBox) o `http(s):` (se reproduce
 * por el proxy Range). Las entradas `demo:` del catálogo de ejemplo no
 * reproducen nada: están ahí para que la interfaz muestre el selector completo.
 */

export type SourceQuality = "4K Remux" | "2160p" | "1080p" | "720p" | "SD";
export type SourceHdr = "Dolby Vision" | "HDR10" | "SDR";
export type SourceAudio = "Castellano 5.1" | "Latino 5.1" | "Dual" | "VO" | "Multi";

export interface CatalogSource {
  id: string;
  label: string;
  quality: SourceQuality;
  hdr: SourceHdr;
  audio: SourceAudio;
  /** Códec real de la pista, solo informativo ("DTS-HD MA", "TrueHD Atmos"). */
  audioCodec?: string;
  size: string;
  /** `magnet:`, `http(s):` o `demo:` (entrada de ejemplo, no reproduce). */
  uri: string;
  /** Hash del torrent si la fuente lo conoce (evita repetir el mismo release). */
  infoHash?: string;
  /** Solo series: temporada y episodio del release, si el nombre lo indica. */
  season?: number;
  episode?: number;
}

export interface CatalogEntry {
  tmdbId: number;
  mediaType?: "movie" | "tv";
  title?: string;
  sources: CatalogSource[];
}

export const DEMO_HINT =
  "Esta es una fuente de ejemplo. Añade tus enlaces en src/data/catalogSources.ts o carga tu catálogo JSON desde Mi Lista.";

const demo = (
  label: string,
  quality: SourceQuality,
  hdr: SourceHdr,
  audio: SourceAudio,
  size: string,
  audioCodec?: string,
): CatalogSource => ({
  id: `${label}-${quality}`,
  label,
  quality,
  hdr,
  audio,
  audioCodec,
  size,
  uri: `demo:${quality}`,
});

export const LOCAL_CATALOG: CatalogEntry[] = [
  {
    tmdbId: 693134,
    mediaType: "movie",
    title: "Dune: Parte Dos",
    sources: [
      demo("Remux UHD · VO+Castellano", "4K Remux", "Dolby Vision", "Castellano 5.1", "62.4 GB", "TrueHD Atmos"),
      demo("BluRay 2160p · Doblaje ES", "2160p", "HDR10", "Castellano 5.1", "18.7 GB", "DTS-HD MA"),
      demo("WEB-DL 1080p · Dual", "1080p", "SDR", "Dual", "8.2 GB", "AC3"),
    ],
  },
  {
    tmdbId: 157336,
    mediaType: "movie",
    title: "Interstellar",
    sources: [
      demo("Remux UHD IMAX", "4K Remux", "Dolby Vision", "Castellano 5.1", "71.2 GB", "DTS-HD MA"),
      demo("BluRay 1080p · Dual", "1080p", "SDR", "Dual", "14.3 GB", "DTS"),
    ],
  },
  {
    tmdbId: 27205,
    mediaType: "movie",
    title: "Origen",
    sources: [
      demo("BluRay 2160p · Castellano", "2160p", "HDR10", "Castellano 5.1", "24.9 GB", "DTS-HD MA"),
      demo("BluRay 1080p · Dual", "1080p", "SDR", "Dual", "11.8 GB", "AC3"),
    ],
  },
  {
    tmdbId: 155,
    mediaType: "movie",
    title: "El caballero oscuro",
    sources: [
      demo("Remux 2160p IMAX", "4K Remux", "Dolby Vision", "Castellano 5.1", "58.2 GB", "TrueHD"),
      demo("BluRay 1080p", "1080p", "SDR", "Castellano 5.1", "12.4 GB", "DTS-HD MA"),
    ],
  },
  {
    tmdbId: 603,
    mediaType: "movie",
    title: "Matrix",
    sources: [
      demo("Remux UHD", "4K Remux", "HDR10", "Castellano 5.1", "49.6 GB", "TrueHD Atmos"),
      demo("WEB-DL 1080p · Dual", "1080p", "SDR", "Dual", "9.1 GB", "EAC3"),
    ],
  },
  {
    tmdbId: 120,
    mediaType: "movie",
    title: "El Señor de los Anillos: La Comunidad del Anillo",
    sources: [
      demo("Extended Remux 2160p", "4K Remux", "Dolby Vision", "Castellano 5.1", "84.1 GB", "DTS-HD MA"),
      demo("Extended 1080p", "1080p", "SDR", "Castellano 5.1", "28.7 GB", "DTS-HD MA"),
    ],
  },
  {
    tmdbId: 872585,
    mediaType: "movie",
    title: "Oppenheimer",
    sources: [
      demo("Remux UHD IMAX", "4K Remux", "Dolby Vision", "Castellano 5.1", "89.3 GB", "DTS-HD MA"),
      demo("WEB-DL 2160p", "2160p", "HDR10", "Dual", "21.4 GB", "EAC3"),
    ],
  },
  {
    tmdbId: 361743,
    mediaType: "movie",
    title: "Top Gun: Maverick",
    sources: [
      demo("Remux UHD", "4K Remux", "Dolby Vision", "Castellano 5.1", "64.8 GB", "TrueHD Atmos"),
      demo("BluRay 1080p", "1080p", "SDR", "Castellano 5.1", "16.2 GB", "DTS-HD MA"),
    ],
  },
  {
    tmdbId: 335984,
    mediaType: "movie",
    title: "Blade Runner 2049",
    sources: [
      demo("Remux 2160p", "4K Remux", "HDR10", "Castellano 5.1", "66.5 GB", "DTS-HD MA"),
      demo("BluRay 1080p · Dual", "1080p", "SDR", "Dual", "15.9 GB", "DTS"),
    ],
  },
  {
    tmdbId: 496243,
    mediaType: "movie",
    title: "Parásitos",
    sources: [
      demo("BluRay 2160p", "2160p", "HDR10", "Dual", "23.1 GB", "DTS-HD MA"),
      demo("BluRay 1080p", "1080p", "SDR", "Dual", "9.6 GB", "AC3"),
    ],
  },
  {
    tmdbId: 76341,
    mediaType: "movie",
    title: "Mad Max: Furia en la carretera",
    sources: [
      demo("Remux UHD", "4K Remux", "Dolby Vision", "Castellano 5.1", "55.7 GB", "TrueHD Atmos"),
      demo("BluRay 1080p", "1080p", "SDR", "Castellano 5.1", "13.8 GB", "DTS-HD MA"),
    ],
  },
  {
    tmdbId: 129,
    mediaType: "movie",
    title: "El viaje de Chihiro",
    sources: [demo("BluRay 1080p · Dual", "1080p", "SDR", "Dual", "10.4 GB", "DTS-HD MA")],
  },
];

// ---------------------------------------------------------------------------
// Normalización de catálogos externos
// ---------------------------------------------------------------------------

export const qualityOf = (value: unknown): SourceQuality => {
  const text = String(value ?? "").trim().toLowerCase();
  // Valores ya normalizados (nuestra vista de Supabase los emite así).
  if (text === "4k remux") return "4K Remux";
  if (text === "2160p") return "2160p";
  if (text === "1080p") return "1080p";
  if (text === "720p") return "720p";
  if (text === "sd") return "SD";
  // Sueltos, como los guarda el catálogo (`4K`, `720p`, `SD`).
  if (text.includes("remux")) return "4K Remux";
  if (text.includes("2160") || text.includes("uhd")) return "2160p";
  if (text === "4k") return "4K Remux";
  if (text.includes("720")) return "720p";
  if (text.includes("480") || text.includes("sd")) return "SD";
  if (text.includes("1080")) return "1080p";
  return "1080p";
};

export const hdrOf = (value: unknown): SourceHdr => {
  const text = String(value ?? "").toLowerCase();
  if (text.includes("dv") || text.includes("dolby")) return "Dolby Vision";
  if (text.includes("hdr")) return "HDR10";
  return "SDR";
};

export const audioOf = (value: unknown): SourceAudio => {
  const text = String(value ?? "").toLowerCase();
  // Varios idiomas explícitos en el mismo release.
  if (text.includes("multi")) return "Multi";
  // Español de España (doblaje peninsular).
  if (
    text.includes("castellano") ||
    text.includes("español") ||
    text.includes("espanol") ||
    text.includes("es-es") ||
    text.includes("es-la") ||
    text.includes("spa") ||
    /\bes\b/.test(text)
  ) {
    return "Castellano 5.1";
  }
  // Español de Latinoamérica.
  if (text.includes("latino") || text.includes("latam")) return "Latino 5.1";
  // Doble audio (castellano + VO), sin concretar cuál.
  if (text.includes("dual")) return "Dual";
  // Versión original: VO, VOSE, original, subtitulado.
  if (
    /\bvo\b/.test(text) ||
    text.includes("vose") ||
    text.includes("original") ||
    text.includes("subtitul") ||
    text.includes("subesp")
  ) {
    return "VO";
  }
  return "Dual";
};

const text = (value: unknown, fallback = ""): string =>
  typeof value === "string" && value.trim() ? value.trim() : fallback;

const number = (value: unknown): number | undefined => {
  const n = Number(value);
  return Number.isFinite(n) && n > 0 ? Math.trunc(n) : undefined;
};

/** `S01E04`, `1x04` o `Temporada 1 Episodio 4` dentro del nombre del release. */
export function episodeOf(value: unknown): { season?: number; episode?: number } {
  const raw = String(value ?? "");
  const patterns = [
    /\bS(\d{1,2})[\s._-]?E(\d{1,3})\b/i,
    /\b(\d{1,2})x(\d{1,3})\b/i,
    /temporada\s*(\d{1,2}).{0,12}?episodio\s*(\d{1,3})/i,
    /cap[íi]tulo\s*(\d{1,2}).{0,6}?x\s*(\d{1,3})/i,
  ];
  for (const pattern of patterns) {
    const match = raw.match(pattern);
    if (match) return { season: Number(match[1]), episode: Number(match[2]) };
  }
  return {};
}

export function normalizeCatalog(raw: unknown): CatalogEntry[] {
  const root = raw as { entries?: unknown; catalog?: unknown } | null;
  const list = Array.isArray(raw)
    ? raw
    : Array.isArray(root?.entries)
      ? root?.entries
      : Array.isArray(root?.catalog)
        ? root?.catalog
        : [];

  const entries: CatalogEntry[] = [];
  for (const candidate of list as unknown[]) {
    const row = candidate as Record<string, unknown> | null;
    if (!row) continue;
    const tmdbId = Number(row.tmdbId ?? row.tmdb_id ?? row.id);
    if (!Number.isFinite(tmdbId) || tmdbId <= 0) continue;

    const rawSources = Array.isArray(row.sources) ? (row.sources as unknown[]) : [];
    const sources: CatalogSource[] = [];
    for (const [index, item] of rawSources.entries()) {
      const source = item as Record<string, unknown> | null;
      if (!source) continue;
      const uri = text(source.uri ?? source.url ?? source.magnet ?? source.link);
      if (!uri) continue;
      const quality = qualityOf(source.quality ?? source.resolution ?? uri);
      // La columna del catálogo manda; si falta, se deduce del nombre del release.
      const derived = episodeOf(source.label ?? source.name ?? uri);
      sources.push({
        id: text(source.id, `${tmdbId}-${index}`),
        label: text(source.label ?? source.name, `Fuente ${index + 1}`),
        quality,
        hdr: hdrOf(source.hdr ?? source.dynamicRange),
        audio: audioOf(source.audio ?? source.lang),
        audioCodec: text(source.audioCodec ?? source.codec) || undefined,
        size: text(source.size, "—"),
        uri,
        infoHash: text(source.infoHash) || undefined,
        season: number(source.season) ?? derived.season,
        episode: number(source.episode) ?? derived.episode,
      });
    }

    const mediaType = row.mediaType === "tv" ? "tv" : row.mediaType === "movie" ? "movie" : undefined;
    entries.push({ tmdbId, mediaType, title: text(row.title) || undefined, sources });
  }
  return entries;
}

/** Une catálogos: las entradas del extra sustituyen a las del base por `tmdbId`. */
export function mergeCatalogs(base: CatalogEntry[], extra: CatalogEntry[]): CatalogEntry[] {
  const byId = new Map<number, CatalogEntry>();
  for (const entry of base) byId.set(entry.tmdbId, entry);
  for (const entry of extra) {
    const previous = byId.get(entry.tmdbId);
    byId.set(entry.tmdbId, {
      ...entry,
      title: entry.title ?? previous?.title,
      sources: entry.sources.length > 0 ? entry.sources : previous?.sources ?? [],
    });
  }
  return [...byId.values()];
}

export function sourcesFor(tmdbId: number, catalog: CatalogEntry[]): CatalogSource[] {
  return catalog.find((entry) => entry.tmdbId === tmdbId)?.sources ?? [];
}

export interface SourceGroup {
  id: string;
  label: string;
  sources: CatalogSource[];
}

/**
 * Agrupa las fuentes de una serie por temporada/episodio.
 *
 * Los releases "pack" (sin episodio en el nombre) van al final y agrupan por
 * temporada, para que no se mezclen con los episodios sueltos.
 */
export function groupByEpisode(sources: CatalogSource[]): SourceGroup[] {
  const episodes = new Map<string, { season: number; episode: number; sources: CatalogSource[] }>();
  const packs = new Map<string, CatalogSource[]>();

  for (const source of sources) {
    if (source.season && source.episode) {
      const key = `${source.season}:${source.episode}`;
      const bucket = episodes.get(key) ?? { season: source.season, episode: source.episode, sources: [] };
      bucket.sources.push(source);
      episodes.set(key, bucket);
      continue;
    }
    const key = source.season ? `t${source.season}` : "general";
    const list = packs.get(key) ?? [];
    list.push(source);
    packs.set(key, list);
  }

  const groups: SourceGroup[] = [...episodes.values()]
    .sort((a, b) => a.season - b.season || a.episode - b.episode)
    .map((bucket) => ({
      id: `${bucket.season}:${bucket.episode}`,
      label: `T${bucket.season} · E${bucket.episode}`,
      sources: bucket.sources,
    }));

  for (const [key, list] of packs) {
    groups.push({
      id: `pack:${key}`,
      label: key === "general" ? "Sin episodio" : `T${key.slice(1)} · Pack`,
      sources: list,
    });
  }
  return groups;
}

/** Etiqueta corta para el badge de las tarjetas: "4K", "2160p", "1080p", "720p", "SD". */
export function qualityBadge(sources: CatalogSource[]): string | null {
  if (sources.some((source) => source.quality === "4K Remux")) return "4K";
  if (sources.some((source) => source.quality === "2160p")) return "2160p";
  if (sources.some((source) => source.quality === "1080p")) return "1080p";
  if (sources.some((source) => source.quality === "720p")) return "720p";
  if (sources.length > 0) return "SD";
  return null;
}

export function hdrBadge(hdr: SourceHdr): string | null {
  if (hdr === "Dolby Vision") return "DV";
  if (hdr === "HDR10") return "HDR10";
  return null;
}

const QUALITY_RANK: Record<SourceQuality, number> = {
  "4K Remux": 5,
  "2160p": 4,
  "1080p": 3,
  "720p": 2,
  SD: 1,
};

/** La fuente de más calidad: la usamos para los badges del hero. */
export function bestSource(sources: CatalogSource[]): CatalogSource | null {
  if (sources.length === 0) return null;
  return [...sources].sort((a, b) => QUALITY_RANK[b.quality] - QUALITY_RANK[a.quality])[0];
}

/** Minúsculas y sin tildes: `Élite` coincide con `Elite`, `Canción` con `Cancion`. */
export function unaccent(value: string): string {
  return value
    .toLowerCase()
    .replaceAll("á", "a")
    .replaceAll("é", "e")
    .replaceAll("í", "i")
    .replaceAll("ó", "o")
    .replaceAll("ú", "u")
    .replaceAll("ü", "u")
    .replaceAll("ñ", "n");
}

/** El título del catálogo local contiene la búsqueda, sin distinguir tildes. */
export function titleIncludes(title: string, query: string): boolean {
  const needle = unaccent(query.trim());
  if (!needle) return false;
  return unaccent(title).includes(needle);
}

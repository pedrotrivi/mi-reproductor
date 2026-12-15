/**
 * Cupo de candidatos de TorBox (discover) en el panel de fuentes.
 *
 * Las fuentes propias y las de DMM se listan enteras: este módulo solo recorta
 * lo que llega de los addons. El cupo es por resolución y por idioma: hasta 6
 * castellano/multi y hasta 2 latino/VO en cada cubo, sin rellenar un cubo con otro.
 */

/**
 * Resoluciones que pueden llegar de `discover.rs` (`quality_of`): `2160p`,
 * `1080p`, `720p` y `SD`. El mapeo es exhaustivo: cualquier valor nuevo cae en
 * `SD` en lugar de desaparecer de la lista.
 */
export type QualityBucket = "2160p" | "1080p" | "720p" | "SD";

/** Valores exactos que publica `discover.rs::quality_of`. */
export const DISCOVER_QUALITIES = ["2160p", "1080p", "720p", "SD"] as const;
export type DiscoverQuality = (typeof DISCOVER_QUALITIES)[number];

/**
 * Mapeo `discover.rs` → cubo del cupo.
 *
 * `satisfies` obliga a cubrir **todos** los valores del backend: si `discover.rs`
 * añade una resolución, TypeScript falla aquí hasta que se decida su cubo.
 */
export const DISCOVER_QUALITY_BUCKET = {
  "2160p": "2160p",
  "1080p": "1080p",
  "720p": "720p",
  SD: "SD",
} satisfies Record<DiscoverQuality, QualityBucket>;

/** Castellano y multi-audio reservados en cada resolución. */
export const ES_MULTI_QUOTA = 6;
/** Latino y versión original en cada resolución. */
export const OTHER_QUOTA = 2;
/** Origen que va primero en el panel (PeLis: castellano de España). */
export const PREFERRED_ORIGIN = "PELIS";
/** Huecos guardados por resolución para el origen preferido. */
export const PREFERRED_QUOTA = 2;

/** Máximo de VO/LAT por cubo. El castellano usa `ES_MULTI_QUOTA`. */
export const TORBOX_QUOTA: Record<QualityBucket, number> = {
  "2160p": OTHER_QUOTA,
  "1080p": OTHER_QUOTA,
  "720p": OTHER_QUOTA,
  SD: OTHER_QUOTA,
};

/** Techo si se llenan los dos cupos en las cuatro resoluciones. */
export const TORBOX_QUOTA_TOTAL = (ES_MULTI_QUOTA + OTHER_QUOTA) * 4;

/** Etiqueta legible de cada cubo (la UI de TorBox pinta la calidad tal cual). */
export const QUALITY_BUCKET_LABEL: Record<QualityBucket, string> = {
  "2160p": "4K",
  "1080p": "1080p",
  "720p": "720p",
  SD: "SD",
};

/**
 * Resolución de un candidato al cubo del cupo.
 *
 * Acepta tanto los valores exactos del backend como variantes de releases
 * (`4K`, `UHD`, `FHD`, `480p`): todo lo que no es 2160/1080/720 cuenta como SD.
 */
export function qualityBucket(quality: string): QualityBucket {
  const text = quality.trim().toLowerCase();
  // Camino exacto: los cuatro valores del backend, sin heurísticas de por medio.
  const exact = DISCOVER_QUALITY_BUCKET[text as DiscoverQuality];
  if (exact) return exact;
  if (text.includes("2160") || text.includes("uhd") || /(^|[^a-z0-9])4k([^a-z0-9]|$)/.test(text)) {
    return "2160p";
  }
  if (text.includes("1080") || text.includes("fhd")) return "1080p";
  if (text.includes("720")) return "720p";
  return "SD";
}

const BASE32 = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/** Hash Base32 (magnet antiguo) → Base16; `null` si no es Base32 válido. */
function base32ToHex(value: string): string | null {
  let bits = "";
  for (const char of value.toUpperCase()) {
    const index = BASE32.indexOf(char);
    if (index < 0) return null;
    bits += index.toString(2).padStart(5, "0");
  }
  if (bits.length !== 160) return null;
  let hex = "";
  for (let offset = 0; offset < bits.length; offset += 8) {
    hex += Number.parseInt(bits.slice(offset, offset + 8), 2)
      .toString(16)
      .padStart(2, "0");
  }
  return hex.length === 40 ? hex : null;
}

/** Normaliza un infoHash (Base16 o Base32) a Base16 en minúsculas. */
export function normalizeHash(value: string): string | null {
  const text = value.trim();
  if (/^[0-9a-f]{40}$/i.test(text)) return text.toLowerCase();
  if (/^[a-z2-7]{32}$/i.test(text)) return base32ToHex(text);
  return null;
}

/**
 * infoHash de una fuente del catálogo: magnet (`urn:btih:…`) o el hash suelto.
 *
 * Las importaciones (1Fichier/MediaFire) son URLs y no aportan hash: se
 * ignoran sin afectar al resto.
 */
export function hashOfUri(uri: string): string | null {
  const text = uri.trim();
  const match = /xt=urn:btih:([a-z0-9]+)/i.exec(text);
  if (match) return normalizeHash(match[1]);
  return normalizeHash(text);
}

/** Conjunto de hashes de las fuentes ya presentes en el catálogo (tipo DMM). */
export function hashesOfUris(uris: Iterable<string>): Set<string> {
  const hashes = new Set<string>();
  for (const uri of uris) {
    const hash = hashOfUri(uri);
    if (hash) hashes.add(hash);
  }
  return hashes;
}

export interface TorboxQuotaResult<T> {
  visible: T[];
  /** Descartados por repetir un hash del catálogo, DMM o mylist. */
  excluded: number;
  /** Descartados por el cupo de su resolución. */
  overQuota: number;
}

/**
 * Aplica exclusión y cupo respetando el orden del backend.
 *
 * El backend ya ordena por score (idioma, caché, calidad) y seeders. Aquí se
 * reserva hueco propio para ES/MULTI para que un 4K en inglés no lo tape, y
 * huecos para el origen preferido (PeLis) en cada resolución: sin ellos, el
 * cupo de castellano se llena antes de llegar a sus filas.
 */
export function applyTorboxQuota<
  T extends {
    infoHash: string;
    quality: string;
    audio?: string;
    directUrl?: string;
    origin?: string;
  },
>(
  candidates: readonly T[],
  excludedHashes: ReadonlySet<string> = new Set(),
): TorboxQuotaResult<T> {
  const visible: T[] = [];
  const preferredTaken: Record<QualityBucket, number> = { "2160p": 0, "1080p": 0, "720p": 0, SD: 0 };
  const otherTaken: Record<QualityBucket, number> = { "2160p": 0, "1080p": 0, "720p": 0, SD: 0 };
  const seen = new Set<string>();
  const placed = new Set<number>();
  let excluded = 0;
  let overQuota = 0;

  /** Identidad del candidato; `null` si repite o está en el catálogo. */
  const identityOf = (candidate: T): string | null => {
    const hash = normalizeHash(candidate.infoHash) ?? candidate.infoHash.trim().toLowerCase();
    const identity = hash || (candidate.directUrl ?? "").trim().toLowerCase();
    // Un mismo hash puede repetirse (varios trackers): se pinta una sola vez.
    if (!identity || (hash && excludedHashes.has(hash)) || seen.has(identity)) {
      return null;
    }
    seen.add(identity);
    return identity;
  };

  /** ¿Cabe en su cupo (castellano o resto) sin pasarse? */
  const fits = (candidate: T): boolean => {
    const bucket = qualityBucket(candidate.quality);
    const preferred = candidate.audio === "ES" || candidate.audio === "MULTI";
    const taken = preferred ? preferredTaken : otherTaken;
    const cap = preferred ? ES_MULTI_QUOTA : OTHER_QUOTA;
    return taken[bucket] < cap;
  };

  const take = (candidate: T): void => {
    const bucket = qualityBucket(candidate.quality);
    if (candidate.audio === "ES" || candidate.audio === "MULTI") preferredTaken[bucket] += 1;
    else otherTaken[bucket] += 1;
    visible.push(candidate);
  };

  /**
   * Pinta un candidato una sola vez: cuenta como excluido si repite, como
   * fuera de cupo si no cabe, y como visible si entra. `reserved` usa el cupo
   * guardado del origen preferido en vez del general.
   */
  const admit = (candidate: T, index: number, reserved: boolean): void => {
    placed.add(index);
    const bucket = qualityBucket(candidate.quality);
    const spanish = candidate.audio === "ES" || candidate.audio === "MULTI";
    if (reserved && spanish) {
      if (preferredTaken[bucket] >= PREFERRED_QUOTA) {
        overQuota += 1;
        return;
      }
    } else if (!fits(candidate)) {
      overQuota += 1;
      return;
    }
    if (identityOf(candidate) === null) {
      excluded += 1;
      return;
    }
    take(candidate);
  };

  // 1) Huecos del origen preferido: van arriba y no los tapa el cupo.
  candidates.forEach((candidate, index) => {
    if ((candidate.origin ?? "").toUpperCase() !== PREFERRED_ORIGIN) return;
    admit(candidate, index, true);
  });

  // 2) La nube de la cuenta ya está en `mylist`: se pinta siempre y no
  //    consume el cupo de los addons.
  candidates.forEach((candidate, index) => {
    if (placed.has(index)) return;
    if (!(candidate.origin ?? "").toLowerCase().includes("cloud")) return;
    placed.add(index);
    if (identityOf(candidate) === null) {
      excluded += 1;
      return;
    }
    visible.push(candidate);
  });

  // 3) El resto, por el orden del backend con los cupos de siempre.
  candidates.forEach((candidate, index) => {
    if (placed.has(index)) return;
    admit(candidate, index, false);
  });

  return { visible, excluded, overQuota };
}

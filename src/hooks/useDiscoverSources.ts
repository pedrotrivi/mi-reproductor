import { useCallback, useEffect, useRef, useState } from "react";
import { errorMessage } from "../lib/tauri";
import {
  audioPreferenceOf,
  discoverSources,
  type DiscoverReport,
  type DiscoverOptions,
} from "../services/discover";
import type { CatalogItem } from "../services/tmdb";

interface DiscoverParams {
  item: CatalogItem | null;
  season?: number;
  episode?: number;
  /** Idiomas de `settings.player.audioLang`; se traducen a la preferencia. */
  audioLang: string;
  /** `false` cuando faltan claves o la ficha no es una película/serie. */
  enabled: boolean;
}

interface DiscoverState {
  report: DiscoverReport | null;
  loading: boolean;
  error: string | null;
  /** Repite la búsqueda ignorando la caché en memoria. */
  reload: () => void;
}

/**
 * Cuántos candidatos se piden al backend.
 *
 * El panel solo enseña 7 (cupo por resolución), pero se piden más porque antes
 * de contar se descartan los hashes que ya están en el catálogo o en `mylist`:
 * sin holgura, excluir un par dejaría algún cubo vacío.
 */
const DISCOVER_POOL = 32;

const toOptions = (
  item: CatalogItem,
  season: number | undefined,
  episode: number | undefined,
  audioLang: string,
): DiscoverOptions => {
  const year = Number.parseInt(item.year, 10);
  const kind = item.kind === "tv" ? "tv" : "movie";
  return {
    query: item.title,
    year: Number.isFinite(year) ? year : undefined,
    kind,
    // Solo las series necesitan episodio; una película nunca lo manda.
    season: kind === "tv" ? season : undefined,
    episode: kind === "tv" ? episode : undefined,
    audio: audioPreferenceOf(audioLang),
    limit: DISCOVER_POOL,
  };
};

/**
 * Lanza `discoverSources` al abrir la ficha y la relanza al cambiar de
 * episodio. La caché vive en el servicio, así que abrir otra vez la misma
 * ficha no vuelve a golpear TMDB/Torrentio.
 */
export function useDiscoverSources({
  item,
  season,
  episode,
  audioLang,
  enabled,
}: DiscoverParams): DiscoverState {
  const [report, setReport] = useState<DiscoverReport | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [nonce, setNonce] = useState(0);

  // Evita que una respuesta lenta de la ficha anterior pise la actual.
  const requestId = useRef(0);
  // El botón «actualizar» pide una búsqueda sin caché solo una vez.
  const forceNext = useRef(false);

  const active = enabled && item !== null && item.kind !== "collection";
  const queryKey = active && item ? JSON.stringify(toOptions(item, season, episode, audioLang)) : "";

  useEffect(() => {
    if (!active || !item) {
      // Invalida cualquier búsqueda en vuelo: si se cierra la ficha, su
      // respuesta ya no debe repintar el panel.
      requestId.current += 1;
      setReport(null);
      setLoading(false);
      setError(null);
      return;
    }
    const id = ++requestId.current;
    const force = forceNext.current;
    forceNext.current = false;
    setLoading(true);
    setError(null);
    void discoverSources(toOptions(item, season, episode, audioLang), force)
      .then((next) => {
        if (requestId.current !== id) return;
        setReport(next);
      })
      .catch((reason: unknown) => {
        if (requestId.current !== id) return;
        setReport(null);
        setError(errorMessage(reason, "no pude buscar fuentes en TorBox"));
      })
      .finally(() => {
        if (requestId.current === id) setLoading(false);
      });
    // `queryKey` resume item/temporada/episodio/idioma; `nonce` fuerza recarga.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [queryKey, nonce, active]);

  const reload = useCallback(() => {
    forceNext.current = true;
    setNonce((value) => value + 1);
  }, []);

  return { report, loading, error, reload };
}

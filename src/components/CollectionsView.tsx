import { useEffect, useState } from "react";
import {
  loadCollection,
  popularCollections,
  searchCollections,
  type CatalogItem,
  type CollectionSummary,
} from "../services/tmdb";
import { useCatalogStore } from "../store/catalogStore";
import { LayersIcon, SearchIcon } from "./Icons";
import { MediaCard } from "./MediaCard";

/**
 * Pestaña Colecciones: búsqueda de sagas (`/search/collection`) y accesos
 * directos a franquicias populares. Abrir una saga carga sus entregas completas
 * y abre la ficha de colección.
 */
export function CollectionsView() {
  const openDetail = useCatalogStore((state) => state.openDetail);
  const [query, setQuery] = useState("");
  const [popular, setPopular] = useState<CatalogItem[]>([]);
  const [results, setResults] = useState<CollectionSummary[]>([]);
  const [searching, setSearching] = useState(false);

  useEffect(() => {
    let cancelled = false;
    popularCollections()
      .then((items) => {
        if (!cancelled) setPopular(items);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    const term = query.trim();
    if (term.length < 1) {
      setResults([]);
      setSearching(false);
      return;
    }
    let cancelled = false;
    setSearching(true);
    const timer = window.setTimeout(() => {
      searchCollections(term)
        .then((found) => {
          if (cancelled) return;
          setResults(found);
          setSearching(false);
        })
        .catch(() => {
          if (!cancelled) setSearching(false);
        });
    }, 300);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [query]);

  const openCollection = (id: number) => {
    void loadCollection(id)
      .then((full) => {
        if (full) openDetail(full);
      })
      .catch(() => {});
  };

  const hasQuery = query.trim().length > 0;

  return (
    <div className="pb-16">
      <div className="sticky top-0 z-20 border-b border-white/5 bg-[#09090f]/90 px-8 py-3 backdrop-blur-xl">
        <div className="flex items-center gap-2 rounded-lg border border-white/10 bg-black/40 px-3 focus-within:border-indigo-400/50">
          <SearchIcon className="h-3.5 w-3.5 shrink-0 text-white/35" />
          <input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="Buscar sagas (Marvel, Alien, Batman…)"
            spellCheck={false}
            className="h-9 min-w-0 flex-1 bg-transparent text-[12px] text-white outline-none placeholder:text-white/25"
          />
        </div>
      </div>

      {!hasQuery && (
        <>
          <div className="px-8 pt-6">
            <h2 className="flex items-center gap-2 text-[15px] font-semibold tracking-tight text-white">
              <LayersIcon className="h-4 w-4 text-indigo-300" />
              Explora franquicias completas
            </h2>
            <p className="mt-0.5 text-[11.5px] text-white/35">
              Busca cualquier saga arriba o empieza por una de las populares.
            </p>
          </div>
          {popular.length > 0 && (
            <div className="grid grid-cols-3 gap-x-3.5 gap-y-6 px-8 pt-5 sm:grid-cols-4 lg:grid-cols-6 xl:grid-cols-7">
              {popular.map((item) => (
                <MediaCard key={item.key} item={item} className="w-full" />
              ))}
            </div>
          )}
        </>
      )}

      {hasQuery && searching && (
        <p className="px-8 pt-6 text-[12.5px] text-white/40">Buscando sagas…</p>
      )}

      {hasQuery && !searching && results.length === 0 && (
        <p className="px-8 pt-6 text-[12.5px] text-white/40">
          Sin sagas para «{query.trim()}». Prueba con el nombre original.
        </p>
      )}

      {hasQuery && results.length > 0 && (
        <div className="grid grid-cols-3 gap-x-3.5 gap-y-6 px-8 pt-6 sm:grid-cols-4 lg:grid-cols-6 xl:grid-cols-7">
          {results.map((summary) => (
            <button
              key={summary.id}
              type="button"
              onClick={() => openCollection(summary.id)}
              className="group block shrink-0 text-left"
              title={summary.name}
            >
              <span className="relative block aspect-[2/3] w-full overflow-hidden rounded-xl border border-white/10 bg-white/[0.03] transition duration-300 group-hover:scale-[1.04] group-hover:border-indigo-400/40">
                {summary.poster ? (
                  <img
                    src={summary.poster}
                    alt=""
                    loading="lazy"
                    decoding="async"
                    draggable={false}
                    className="h-full w-full object-cover"
                  />
                ) : (
                  <span className="absolute inset-0 grid place-items-center bg-[radial-gradient(circle_at_30%_20%,rgba(99,102,241,0.35),transparent_60%)]">
                    <LayersIcon className="h-9 w-9 text-white/25" />
                  </span>
                )}
                <span className="absolute left-2 top-2 rounded-md border border-white/10 bg-black/65 px-1.5 py-0.5 text-[9px] font-bold uppercase tracking-wider text-white/80 backdrop-blur-md">
                  Saga
                </span>
              </span>
              <span className="mt-2 block px-0.5">
                <span className="line-clamp-2 text-[12.5px] font-medium leading-tight text-white/80 group-hover:text-white">
                  {summary.name}
                </span>
              </span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

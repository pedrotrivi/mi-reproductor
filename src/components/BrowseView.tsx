import { useEffect, useRef, useState } from "react";
import {
  browseCatalog,
  cachedBrowse,
  loadGenres,
  STREAMING_PLATFORMS,
  type BrowseSort,
  type BrowseYear,
  type CatalogItem,
  type CatalogRow,
  type Genre,
} from "../services/tmdb";
import { MediaCard } from "./MediaCard";
import { MediaRow } from "./MediaRow";

const YEARS: Array<{ id: BrowseYear; label: string }> = [
  { id: "all", label: "Todos" },
  { id: "2026", label: "2026" },
  { id: "2025", label: "2025" },
  { id: "2024", label: "2024" },
  { id: "2023", label: "2023" },
  { id: "2022", label: "2022" },
  { id: "2021", label: "2021" },
  { id: "2020", label: "2020" },
  { id: "2010s", label: "2010–2019" },
  { id: "2000s", label: "2000–2009" },
  { id: "1990s", label: "1990–1999" },
  { id: "1980s", label: "1980–1989" },
  { id: "before1980", label: "Anteriores a 1980" },
];

const SORTS: Array<{ id: BrowseSort; label: string }> = [
  { id: "popular", label: "Populares" },
  { id: "top", label: "Mejor valoradas" },
  { id: "recent", label: "Estrenos recientes" },
];

function yearFromText(raw: string): BrowseYear | null {
  const text = raw.trim();
  if (!text || /^todos$/i.test(text)) return "all";
  const preset = YEARS.find(
    (option) => option.id === text || option.label.toLowerCase() === text.toLowerCase(),
  );
  if (preset) return preset.id;
  if (/^\d{4}$/.test(text)) {
    const value = Number(text);
    if (value >= 1880 && value <= 2035) return text;
  }
  return null;
}

export function BrowseView({ kind, imported }: { kind: "movie" | "tv"; imported?: CatalogRow }) {
  const [genreId, setGenreId] = useState<number | null>(null);
  const [providerId, setProviderId] = useState<number | null>(null);
  const [year, setYear] = useState<BrowseYear>("all");
  const [yearText, setYearText] = useState("");
  const [sort, setSort] = useState<BrowseSort>("popular");
  const [genres, setGenres] = useState<Genre[]>([]);
  const [items, setItems] = useState<CatalogItem[]>([]);
  const [page, setPage] = useState(1);
  const [totalPages, setTotalPages] = useState(1);
  const [loading, setLoading] = useState(true);
  const [loadingMore, setLoadingMore] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const moreRef = useRef<HTMLButtonElement>(null);
  const requestId = useRef(0);
  const loadingMoreRef = useRef(false);

  useEffect(() => {
    let cancelled = false;
    loadGenres(kind)
      .then((list) => {
        if (!cancelled) setGenres(list);
      })
      .catch(() => {
        if (!cancelled) setGenres([]);
      });
    return () => {
      cancelled = true;
    };
  }, [kind]);

  useEffect(() => {
    const id = ++requestId.current;
    loadingMoreRef.current = false;
    const query = { kind, genreId, year, sort, providerId, page: 1 };
    const cached = cachedBrowse(query);
    if (cached) {
      setItems(cached.items);
      setPage(1);
      setTotalPages(cached.totalPages);
      setLoading(false);
      setLoadingMore(false);
      setError(null);
      return;
    }
    setLoading(true);
    setError(null);
    browseCatalog(query)
      .then((result) => {
        if (id !== requestId.current) return;
        setItems(result.items);
        setPage(1);
        setTotalPages(result.totalPages);
        setLoading(false);
      })
      .catch((reason: unknown) => {
        if (id !== requestId.current) return;
        setItems([]);
        setLoading(false);
        setError(reason instanceof Error ? reason.message : "no pude cargar el catálogo");
      });
  }, [kind, genreId, year, sort, providerId]);

  const loadMore = () => {
    if (loading || loadingMoreRef.current || page >= totalPages) return;
    const next = page + 1;
    const id = requestId.current;
    loadingMoreRef.current = true;
    setLoadingMore(true);
    browseCatalog({ kind, genreId, year, sort, providerId, page: next })
      .then((result) => {
        if (id !== requestId.current) return;
        setItems((current) => {
          const seen = new Set(current.map((item) => item.key));
          return [...current, ...result.items.filter((item) => !seen.has(item.key))];
        });
        setPage(next);
        setTotalPages(result.totalPages);
      })
      .catch((reason: unknown) => {
        if (id !== requestId.current) return;
        setError(reason instanceof Error ? reason.message : "no pude cargar más títulos");
      })
      .finally(() => {
        loadingMoreRef.current = false;
        if (id === requestId.current) setLoadingMore(false);
      });
  };

  useEffect(() => {
    const node = moreRef.current;
    if (!node || loading || page >= totalPages) return;
    const root = node.closest(".home-scroll");
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) loadMore();
      },
      { root: root instanceof Element ? root : null, rootMargin: "240px" },
    );
    observer.observe(node);
    return () => observer.disconnect();
    // loadMore lee el page y los filtros de este render.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [loading, loadingMore, page, totalPages, kind, genreId, year, sort, providerId]);

  const selectClass =
    "scheme-dark h-7 rounded-full border border-white/10 bg-[#12121b] px-3 text-[11px] text-white/75 outline-none transition hover:border-white/20 focus:border-indigo-400/50";

  return (
    <div className="pb-16">
      <div className="sticky top-0 z-20 border-b border-white/5 bg-[#09090f]/90 px-8 py-3 backdrop-blur-xl">
        <div className="flex flex-wrap items-center gap-2">
          <label className="sr-only" htmlFor={`browse-genre-${kind}`}>
            Género
          </label>
          <select
            id={`browse-genre-${kind}`}
            value={genreId ?? ""}
            onChange={(event) => setGenreId(event.target.value ? Number(event.target.value) : null)}
            className={`${selectClass} max-w-[12rem]`}
          >
            <option value="">Todas</option>
            {genres.map((genre) => (
              <option key={genre.id} value={genre.id}>
                {genre.name}
              </option>
            ))}
          </select>
          <label className="sr-only" htmlFor={`browse-provider-${kind}`}>
            Plataforma
          </label>
          <select
            id={`browse-provider-${kind}`}
            value={providerId ?? ""}
            onChange={(event) => setProviderId(event.target.value ? Number(event.target.value) : null)}
            className={`${selectClass} max-w-[11rem]`}
          >
            <option value="">Todas las plataformas</option>
            {STREAMING_PLATFORMS.map((provider) => (
              <option key={provider.id} value={provider.id}>
                {provider.name}
              </option>
            ))}
          </select>
          <label className="sr-only" htmlFor={`browse-year-${kind}`}>
            Año
          </label>
          <input
            id={`browse-year-${kind}`}
            list={`browse-years-${kind}`}
            value={yearText}
            inputMode="numeric"
            placeholder="Año"
            spellCheck={false}
            onChange={(event) => {
              const next = event.target.value;
              setYearText(next);
              const parsed = yearFromText(next);
              if (parsed) setYear(parsed);
            }}
            onBlur={() => {
              const parsed = yearFromText(yearText);
              if (parsed) {
                setYear(parsed);
                const preset = YEARS.find((option) => option.id === parsed);
                setYearText(parsed === "all" ? "" : (preset?.label ?? parsed));
              } else {
                setYearText(year === "all" ? "" : (YEARS.find((option) => option.id === year)?.label ?? year));
              }
            }}
            className={`${selectClass} w-[8.5rem] placeholder:text-white/30`}
          />
          <datalist id={`browse-years-${kind}`}>
            {YEARS.map((option) => (
              <option key={option.id} value={option.label} />
            ))}
          </datalist>
          <label className="sr-only" htmlFor={`browse-sort-${kind}`}>
            Orden
          </label>
          <select
            id={`browse-sort-${kind}`}
            value={sort}
            onChange={(event) => setSort(event.target.value as BrowseSort)}
            className={selectClass}
          >
            {SORTS.map((option) => (
              <option key={option.id} value={option.id}>
                {option.label}
              </option>
            ))}
          </select>
        </div>
      </div>

      {imported && imported.items.length > 0 && (
        <div className="pt-6">
          <MediaRow title={imported.title} subtitle={imported.subtitle} items={imported.items} />
        </div>
      )}

      {loading && (
        <div className="grid grid-cols-3 gap-x-3.5 gap-y-6 px-8 pt-6 sm:grid-cols-4 lg:grid-cols-6 xl:grid-cols-7">
          {Array.from({ length: 14 }).map((_, index) => (
            <div key={index} className="aspect-[2/3] animate-pulse rounded-xl border border-white/5 bg-white/[0.035]" />
          ))}
        </div>
      )}

      {!loading && error && items.length === 0 && (
        <p className="px-8 pt-8 text-[12.5px] text-red-300/85">{error}</p>
      )}

      {!loading && !error && items.length === 0 && (
        <p className="px-8 pt-8 text-[12.5px] text-white/40">
          No hay títulos con estos filtros. Si TMDB no está configurado, añádelo en Ajustes → Servicios.
        </p>
      )}

      {!loading && items.length > 0 && (
        <div className="grid grid-cols-3 gap-x-3.5 gap-y-6 px-8 pt-6 sm:grid-cols-4 lg:grid-cols-6 xl:grid-cols-7">
          {items.map((item) => (
            <MediaCard key={item.key} item={item} className="w-full" />
          ))}
        </div>
      )}

      {!loading && error && items.length > 0 && (
        <p className="px-8 pt-4 text-[11.5px] text-red-300/80">{error}</p>
      )}

      {!loading && page < totalPages && (
        <div className="flex justify-center px-8 pt-6">
          <button
            ref={moreRef}
            type="button"
            onClick={loadMore}
            disabled={loadingMore}
            className="h-8 rounded-full border border-white/10 bg-white/[0.04] px-4 text-[11.5px] text-white/70 transition hover:border-indigo-400/40 hover:text-white disabled:opacity-60"
          >
            {loadingMore ? "Cargando…" : "Cargar más"}
          </button>
        </div>
      )}
    </div>
  );
}

import { useMemo } from "react";
import type { ReactNode } from "react";
import banner from "../assets/banner.jpg";
import { bestSource, hdrBadge, sourcesFor } from "../data/catalogSources";
import { formatRuntime } from "../lib/format";
import type { CatalogItem } from "../services/tmdb";
import { useCatalogStore } from "../store/catalogStore";
import { BoltIcon, CheckIcon, InfoIcon, PlayIcon, PlusIcon, StarIcon } from "./Icons";

function Badge({ children, tone = "glass" }: { children: ReactNode; tone?: "glass" | "indigo" | "violet" }) {
  const tones = {
    glass: "border-white/15 bg-white/10 text-white/85",
    indigo: "border-indigo-300/35 bg-indigo-500/25 text-indigo-100",
    violet: "border-violet-300/30 bg-violet-500/25 text-violet-100",
  } as const;
  return (
    <span
      className={`rounded-md border px-2 py-0.5 text-[10px] font-semibold uppercase tracking-wider backdrop-blur-md ${tones[tone]}`}
    >
      {children}
    </span>
  );
}

export function HeroBanner({ item }: { item: CatalogItem | null }) {
  const catalog = useCatalogStore((state) => state.catalog);
  const openDetail = useCatalogStore((state) => state.openDetail);
  const toggleWatchlist = useCatalogStore((state) => state.toggleWatchlist);
  const watchlist = useCatalogStore((state) => state.watchlist);
  const continueList = useCatalogStore((state) => state.continueList);

  const sources = useMemo(() => (item ? sourcesFor(item.tmdbId, catalog) : []), [item, catalog]);
  const best = bestSource(sources);
  const hdr = best ? hdrBadge(best.hdr) : null;
  const saved = item ? watchlist.some((entry) => entry.key === item.key) : false;
  const progress = item ? continueList.find((entry) => entry.key === item.key) : undefined;

  // Sin título destacado (catálogo cargando o vacío) el hero muestra el banner
  // de la app, para que al abrirla nunca se vea un hueco negro.
  const image = item?.backdrop ?? item?.poster ?? banner;
  const cover = item?.backdrop
    ? "object-cover"
    : item?.poster
      ? "scale-110 object-cover blur-md"
      : "object-cover";

  return (
    <section className="relative h-[430px] w-full shrink-0 overflow-hidden lg:h-[470px]">
      <img
        src={image}
        alt=""
        aria-hidden="true"
        draggable={false}
        className={`absolute inset-0 h-full w-full ${cover}`}
      />

      <div className="absolute inset-0 bg-gradient-to-t from-[#09090f] via-[#09090f]/70 to-[#09090f]/25" />
      <div className="absolute inset-0 bg-gradient-to-r from-[#09090f] via-[#09090f]/80 to-transparent" />

      <div className="relative flex h-full max-w-[52rem] flex-col justify-end px-8 pb-14">
        <div className="mb-3 flex items-center gap-2 text-[10px] font-semibold uppercase tracking-[0.24em] text-indigo-300">
          <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-indigo-400" />
          Destacado en tu biblioteca
        </div>

        <h1 className="text-balance text-[34px] font-bold leading-[1.04] tracking-tight text-white drop-shadow-[0_4px_24px_rgba(0,0,0,0.8)] lg:text-[44px]">
          {item?.title ?? "Tu catálogo de cine en casa"}
        </h1>

        <div className="mt-3 flex flex-wrap items-center gap-x-3 gap-y-2 text-[12px] text-white/60">
          {item?.rating ? (
            <span className="flex items-center gap-1 font-semibold text-white/85">
              <StarIcon className="h-3.5 w-3.5 text-amber-400" />
              {item.rating.toFixed(1)}
            </span>
          ) : null}
          {item?.year && <span>{item.year}</span>}
          {item?.runtime ? <span>{formatRuntime(item.runtime)}</span> : null}
          {item?.kind === "collection" && item.parts ? <span>{item.parts.length} películas</span> : null}
          {item?.kind === "tv" && <span>Serie</span>}
        </div>

        {item?.overview && (
          <p className="mt-3 line-clamp-3 max-w-[46rem] text-[13px] leading-relaxed text-white/60">{item.overview}</p>
        )}

        {best && (
          <div className="mt-4 flex flex-wrap items-center gap-2">
            <Badge tone="indigo">{best.quality === "4K Remux" ? "4K Remux" : best.quality}</Badge>
            {hdr && <Badge tone="violet">{hdr}</Badge>}
            <Badge>{best.audio}</Badge>
            {best.audioCodec && <Badge>{best.audioCodec}</Badge>}
            <Badge>{best.size}</Badge>
          </div>
        )}

        <div className="mt-6 flex items-center gap-2.5">
          <button
            type="button"
            onClick={() => item && openDetail(item)}
            disabled={!item}
            className="flex h-11 items-center gap-2 rounded-full bg-gradient-to-r from-indigo-500 to-purple-600 px-6 text-[13px] font-semibold text-white shadow-[0_10px_30px_rgba(99,102,241,0.45)] transition hover:brightness-110 active:scale-[0.98] disabled:opacity-40"
          >
            <PlayIcon className="h-4 w-4" />
            {progress ? "Reanudar" : "Reproducir"}
          </button>

          <button
            type="button"
            onClick={() => item && toggleWatchlist(item)}
            disabled={!item}
            className="flex h-11 items-center gap-2 rounded-full border border-white/15 bg-white/10 px-5 text-[13px] font-medium text-white/85 backdrop-blur-md transition hover:bg-white/15 hover:text-white disabled:opacity-40"
          >
            {saved ? <CheckIcon className="h-4 w-4" /> : <PlusIcon className="h-4 w-4" />}
            {saved ? "En Mi Lista" : "Mi Lista"}
          </button>

          <button
            type="button"
            onClick={() => item && openDetail(item)}
            disabled={!item}
            className="flex h-11 items-center gap-2 rounded-full border border-white/10 px-4 text-[12.5px] text-white/55 transition hover:border-white/20 hover:text-white disabled:opacity-40"
          >
            <InfoIcon className="h-4 w-4" />
            Fuentes
            {sources.length > 0 && (
              <span className="rounded-full bg-white/10 px-1.5 py-0.5 font-mono text-[10px] text-white/70">
                {sources.length}
              </span>
            )}
          </button>

          {sources.length > 0 && (
            <span className="ml-1 flex items-center gap-1 text-[11px] text-emerald-300/80">
              <BoltIcon className="h-3 w-3" />
              Instant
            </span>
          )}
        </div>
      </div>

      <div className="pointer-events-none absolute inset-x-0 bottom-0 h-24 bg-gradient-to-t from-[#09090f] to-transparent" />
    </section>
  );
}

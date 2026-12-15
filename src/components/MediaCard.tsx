import { useMemo, useState } from "react";
import { qualityBadge, sourcesFor } from "../data/catalogSources";
import type { CatalogItem } from "../services/tmdb";
import { useCatalogStore } from "../store/catalogStore";
import { LayersIcon, PlayIcon, StarIcon } from "./Icons";

interface MediaCardProps {
  item: CatalogItem;
  className?: string;
  /** 0..1, para la barra de “continuar viendo”. */
  progress?: number;
  onOpen?: () => void;
}

function FallbackArt({ title, collection }: { title: string; collection: boolean }) {
  const initials = title
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((word) => word[0]?.toUpperCase() ?? "")
    .join("");

  return (
    <div className="absolute inset-0 grid place-items-center bg-[radial-gradient(circle_at_30%_20%,rgba(99,102,241,0.35),transparent_60%),radial-gradient(circle_at_70%_80%,rgba(168,85,247,0.25),transparent_55%)]">
      {collection ? (
        <LayersIcon className="h-9 w-9 text-white/25" />
      ) : (
        <span className="text-2xl font-black tracking-tight text-white/25">{initials || "?"}</span>
      )}
    </div>
  );
}

export function MediaCard({ item, className = "w-[150px]", progress, onOpen }: MediaCardProps) {
  const catalog = useCatalogStore((state) => state.catalog);
  const openDetail = useCatalogStore((state) => state.openDetail);
  const [broken, setBroken] = useState(false);

  const sources = useMemo(() => sourcesFor(item.tmdbId, catalog), [item.tmdbId, catalog]);
  const badge = item.kind === "collection" ? "SAGA" : qualityBadge(sources);
  const is4k = badge === "4K";
  const image = item.poster;
  const meta = [item.year, item.kind === "collection" && item.parts ? `${item.parts.length} películas` : item.kind === "tv" ? "Serie" : null]
    .filter(Boolean)
    .join(" · ");

  return (
    <button
      type="button"
      onClick={() => (onOpen ? onOpen() : openDetail(item))}
      className={`group block shrink-0 text-left ${className}`}
      title={item.title}
    >
      <div className="relative aspect-[2/3] w-full overflow-hidden rounded-xl border border-white/10 bg-white/[0.03] shadow-[0_10px_28px_rgba(0,0,0,0.45)] transition duration-300 ease-out group-hover:scale-[1.04] group-hover:border-indigo-400/40 group-hover:shadow-[0_18px_44px_rgba(79,70,229,0.28)]">
        {image && !broken ? (
          <img
            src={image}
            alt={item.title}
            loading="lazy"
            decoding="async"
            draggable={false}
            onError={() => setBroken(true)}
            className="h-full w-full object-cover"
          />
        ) : (
          <FallbackArt title={item.title} collection={item.kind === "collection"} />
        )}

        <div className="absolute inset-0 bg-gradient-to-t from-black/85 via-black/5 to-transparent opacity-80 transition group-hover:opacity-100" />

        {badge && (
          <span
            className={`absolute left-2 top-2 rounded-md px-1.5 py-0.5 text-[9px] font-bold uppercase tracking-wider backdrop-blur-md ${
              is4k
                ? "border border-indigo-300/30 bg-indigo-500/85 text-white shadow-[0_0_14px_rgba(99,102,241,0.55)]"
                : "border border-white/10 bg-black/65 text-white/80"
            }`}
          >
            {badge}
          </span>
        )}

        {item.rating > 0 && (
          <span className="absolute right-2 top-2 flex items-center gap-0.5 rounded-md bg-black/70 px-1.5 py-0.5 text-[9.5px] font-semibold text-white/85 backdrop-blur-md">
            <StarIcon className="h-2.5 w-2.5 text-amber-400" />
            {item.rating.toFixed(1)}
          </span>
        )}

        <span className="absolute inset-0 grid place-items-center opacity-0 transition duration-300 group-hover:opacity-100">
          <span className="grid h-11 w-11 place-items-center rounded-full border border-white/25 bg-white/15 text-white backdrop-blur-md">
            <PlayIcon className="ml-0.5 h-4 w-4" />
          </span>
        </span>

        {progress != null && progress > 0 && (
          <span className="absolute inset-x-0 bottom-0 h-[3px] bg-white/15">
            <span
              className="block h-full bg-gradient-to-r from-indigo-400 to-purple-400"
              style={{ width: `${Math.min(100, Math.max(2, progress * 100))}%` }}
            />
          </span>
        )}
      </div>

      <div className="mt-2 px-0.5">
        <p className="truncate text-[12.5px] font-medium leading-tight text-white/80 transition group-hover:text-white">
          {item.title}
        </p>
        {meta && <p className="mt-0.5 truncate text-[10.5px] text-white/35">{meta}</p>}
      </div>
    </button>
  );
}

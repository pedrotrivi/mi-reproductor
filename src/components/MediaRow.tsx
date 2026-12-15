import { useRef } from "react";
import type { CatalogItem } from "../services/tmdb";
import { ChevronLeftIcon, ChevronRightIcon } from "./Icons";
import { MediaCard } from "./MediaCard";

interface MediaRowProps {
  title: string;
  subtitle?: string;
  items: CatalogItem[];
  /** Progreso por clave de item, para la fila de “continuar viendo”. */
  progressOf?: (item: CatalogItem) => number | undefined;
  onOpen?: (item: CatalogItem) => void;
}

export function MediaRow({ title, subtitle, items, progressOf, onOpen }: MediaRowProps) {
  const scroller = useRef<HTMLDivElement | null>(null);

  if (items.length === 0) return null;

  const nudge = (direction: 1 | -1) => {
    const node = scroller.current;
    if (!node) return;
    node.scrollBy({ left: direction * node.clientWidth * 0.85, behavior: "smooth" });
  };

  return (
    <section className="group/row space-y-3">
      <div className="flex items-end justify-between gap-4 px-8">
        <div className="min-w-0">
          <h2 className="flex items-center gap-2 text-[15px] font-semibold tracking-tight text-white">
            <span className="h-3.5 w-[3px] rounded-full bg-gradient-to-b from-indigo-400 to-purple-500" />
            {title}
          </h2>
          {subtitle && <p className="mt-0.5 truncate pl-[11px] text-[11.5px] text-white/35">{subtitle}</p>}
        </div>

        <div className="flex shrink-0 items-center gap-1.5 opacity-0 transition duration-300 group-hover/row:opacity-100">
          <button
            type="button"
            onClick={() => nudge(-1)}
            aria-label={`Desplazar ${title} a la izquierda`}
            className="grid h-7 w-7 place-items-center rounded-full border border-white/10 bg-white/5 text-white/60 transition hover:bg-white/15 hover:text-white"
          >
            <ChevronLeftIcon className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            onClick={() => nudge(1)}
            aria-label={`Desplazar ${title} a la derecha`}
            className="grid h-7 w-7 place-items-center rounded-full border border-white/10 bg-white/5 text-white/60 transition hover:bg-white/15 hover:text-white"
          >
            <ChevronRightIcon className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      <div
        ref={scroller}
        className="no-scrollbar flex gap-3.5 overflow-x-auto scroll-smooth px-8 pb-3 pt-1"
      >
        {items.map((item) => (
          <MediaCard
            key={item.key}
            item={item}
            progress={progressOf?.(item)}
            onOpen={onOpen ? () => onOpen(item) : undefined}
            className="w-[128px] shrink-0 sm:w-[140px] lg:w-[152px]"
          />
        ))}
      </div>
    </section>
  );
}

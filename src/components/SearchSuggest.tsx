import { useEffect, useRef, useState } from "react";
import type { KeyboardEvent } from "react";
import { cachedSuggest, suggestSearch, type SuggestHit } from "../services/tmdb";
import { useCatalogStore } from "../store/catalogStore";
import { CloseIcon, SearchIcon } from "./Icons";
import { PersonAvatar } from "./PersonFilmography";

function isAbort(error: unknown): boolean {
  return error instanceof DOMException && error.name === "AbortError";
}

export function SearchSuggest() {
  const query = useCatalogStore((state) => state.query);
  const setQuery = useCatalogStore((state) => state.setQuery);
  const openDetail = useCatalogStore((state) => state.openDetail);
  const openPerson = useCatalogStore((state) => state.openPerson);
  const [hits, setHits] = useState<SuggestHit[]>([]);
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  const [loading, setLoading] = useState(false);
  const boxRef = useRef<HTMLDivElement>(null);
  const dismissed = useRef(false);

  useEffect(() => {
    const term = query.trim();
    if (term.length < 2) {
      setHits([]);
      setLoading(false);
      setOpen(false);
      return;
    }

    const cached = cachedSuggest(term);
    if (cached) {
      setHits(cached);
      setActive(0);
      setLoading(false);
      if (!dismissed.current) setOpen(true);
      return;
    }

    const controller = new AbortController();
    const timer = window.setTimeout(() => {
      setLoading(true);
      suggestSearch(term, controller.signal)
        .then((found) => {
          if (controller.signal.aborted) return;
          setHits(found);
          setActive(0);
          setLoading(false);
          if (!dismissed.current) setOpen(true);
        })
        .catch((error: unknown) => {
          if (controller.signal.aborted || isAbort(error)) return;
          setHits([]);
          setLoading(false);
        });
    }, 250);

    return () => {
      controller.abort();
      window.clearTimeout(timer);
    };
  }, [query]);

  useEffect(() => {
    const onPointer = (event: MouseEvent) => {
      if (!boxRef.current?.contains(event.target as Node)) {
        dismissed.current = true;
        setOpen(false);
      }
    };
    window.addEventListener("mousedown", onPointer);
    return () => window.removeEventListener("mousedown", onPointer);
  }, []);

  const choose = (hit: SuggestHit) => {
    dismissed.current = true;
    setOpen(false);
    if (hit.kind === "person") openPerson(hit.id);
    else openDetail(hit.item);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Escape") {
      if (!open) return;
      event.preventDefault();
      event.stopPropagation();
      dismissed.current = true;
      setOpen(false);
      return;
    }
    if ((event.key === "ArrowDown" || event.key === "ArrowUp") && !open && hits.length > 0) {
      event.preventDefault();
      dismissed.current = false;
      setOpen(true);
      return;
    }
    if (!open || hits.length === 0) return;
    if (event.key === "ArrowDown") {
      event.preventDefault();
      setActive((index) => Math.min(hits.length - 1, index + 1));
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      setActive((index) => Math.max(0, index - 1));
    } else if (event.key === "Enter") {
      event.preventDefault();
      const hit = hits[active] ?? hits[0];
      if (hit) choose(hit);
    }
  };

  const visible = open && query.trim().length >= 2;

  return (
    <div ref={boxRef} className="relative">
      <SearchIcon className="pointer-events-none absolute left-3 top-1/2 z-10 h-3.5 w-3.5 -translate-y-1/2 text-white/35" />
      <input
        value={query}
        onChange={(event) => {
          dismissed.current = false;
          setQuery(event.target.value);
        }}
        onFocus={() => {
          if (!dismissed.current && query.trim().length >= 2 && (hits.length > 0 || loading)) setOpen(true);
        }}
        onKeyDown={onKeyDown}
        placeholder="Buscar películas, series, actores…"
        spellCheck={false}
        role="combobox"
        aria-expanded={visible}
        aria-controls="search-suggest"
        aria-activedescendant={visible && hits[active] ? `suggest-${active}` : undefined}
        autoComplete="off"
        className="h-9 w-40 rounded-full border border-white/10 bg-white/[0.04] pl-8 pr-8 text-[12px] text-white outline-none transition placeholder:text-white/25 focus:w-64 focus:border-indigo-400/50 focus:bg-white/[0.07] focus:ring-2 focus:ring-indigo-500/15 lg:w-56"
      />
      {query && (
        <button
          type="button"
          aria-label="Limpiar búsqueda"
          onClick={() => {
            dismissed.current = true;
            setOpen(false);
            setQuery("");
          }}
          className="absolute right-2 top-1/2 grid h-5 w-5 -translate-y-1/2 place-items-center rounded-full text-white/40 transition hover:bg-white/10 hover:text-white"
        >
          <CloseIcon className="h-3 w-3" />
        </button>
      )}

      {visible && (
        <div
          id="search-suggest"
          role="listbox"
          className="absolute right-0 top-[calc(100%+8px)] z-50 w-[22rem] overflow-hidden rounded-xl border border-white/10 bg-[#12121b]/95 py-1 shadow-[0_18px_50px_rgba(0,0,0,0.55)] backdrop-blur-xl"
        >
          {loading && hits.length === 0 && (
            <p className="px-3 py-2.5 text-[11.5px] text-white/40">Buscando…</p>
          )}
          {!loading && hits.length === 0 && (
            <p className="px-3 py-2.5 text-[11.5px] text-white/40">Sin coincidencias</p>
          )}
          {hits.map((hit, index) => (
            <button
              key={hit.kind === "person" ? `person-${hit.id}` : hit.item.key}
              id={`suggest-${index}`}
              type="button"
              role="option"
              aria-selected={index === active}
              onMouseEnter={() => setActive(index)}
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => choose(hit)}
              className={`flex w-full items-center gap-2.5 px-2.5 py-1.5 text-left ${
                index === active ? "bg-white/10" : "hover:bg-white/[0.05]"
              }`}
            >
              {hit.kind === "person" ? (
                <PersonAvatar name={hit.name} profile={hit.profile} className="h-8 w-8" />
              ) : hit.thumb ? (
                <img src={hit.thumb} alt="" className="h-10 w-7 shrink-0 rounded-md object-cover" />
              ) : (
                <span className="grid h-10 w-7 shrink-0 place-items-center rounded-md bg-white/[0.06] text-[9px] text-white/30">
                  {hit.item.title.slice(0, 1)}
                </span>
              )}
              <span className="min-w-0 flex-1">
                <span className="flex items-baseline gap-1.5">
                  <span className="truncate text-[12px] text-white/90">
                    {hit.kind === "person" ? hit.name : hit.item.title}
                  </span>
                  {hit.kind !== "person" && hit.item.year && (
                    <span className="shrink-0 text-[10.5px] text-white/35">{hit.item.year}</span>
                  )}
                </span>
                {hit.kind === "person" && hit.knownFor && (
                  <span className="mt-0.5 block truncate text-[10.5px] text-white/40">{hit.knownFor}</span>
                )}
              </span>
              <span className="shrink-0 rounded-full border border-white/10 px-1.5 py-0.5 text-[9px] uppercase tracking-wide text-indigo-200/75">
                {hit.kind === "person" ? "Actor / Persona" : hit.kind === "tv" ? "Serie" : "Película"}
              </span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

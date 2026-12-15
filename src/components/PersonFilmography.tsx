import { useEffect, useMemo, useState } from "react";
import {
  loadPerson,
  personRole,
  type FilmCredit,
  type PersonProfile,
} from "../services/tmdb";
import { useCatalogStore } from "../store/catalogStore";
import { CloseIcon } from "./Icons";
import { MediaCard } from "./MediaCard";

type KindFilter = "all" | "movie" | "tv";
type FilmSort = "popularity" | "date";

function initialsOf(name: string): string {
  return name
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((word) => word[0]?.toUpperCase() ?? "")
    .join("");
}

export function PersonAvatar({
  name,
  profile,
  className = "h-16 w-16",
}: {
  name: string;
  profile: string | null;
  className?: string;
}) {
  const [broken, setBroken] = useState(false);
  return (
    <span
      className={`relative grid shrink-0 place-items-center overflow-hidden rounded-full border border-white/10 bg-white/[0.05] ${className}`}
    >
      {profile && !broken ? (
        <img
          src={profile}
          alt=""
          loading="lazy"
          decoding="async"
          draggable={false}
          onError={() => setBroken(true)}
          className="h-full w-full object-cover"
        />
      ) : (
        <span className="text-[12px] font-semibold tracking-wide text-white/40">{initialsOf(name) || "?"}</span>
      )}
    </span>
  );
}

function formatBirthday(iso: string): string {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(iso)) return iso;
  const date = new Date(`${iso}T00:00:00`);
  return date.toLocaleDateString("es-ES", { day: "numeric", month: "short", year: "numeric" });
}

function Pill({
  active,
  label,
  onClick,
}: {
  active: boolean;
  label: string;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={`h-7 rounded-full border px-3 text-[11px] transition ${
        active
          ? "border-indigo-400/40 bg-indigo-500/20 text-white"
          : "border-white/10 bg-white/[0.03] text-white/50 hover:text-white/80"
      }`}
    >
      {label}
    </button>
  );
}

export function PersonFilmography() {
  const personId = useCatalogStore((state) => state.personId);
  const closePerson = useCatalogStore((state) => state.closePerson);
  const openDetail = useCatalogStore((state) => state.openDetail);
  const [profile, setProfile] = useState<PersonProfile | null>(null);
  const [works, setWorks] = useState<FilmCredit[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [kind, setKind] = useState<KindFilter>("all");
  const [sort, setSort] = useState<FilmSort>("popularity");
  const [bioOpen, setBioOpen] = useState(false);

  useEffect(() => {
    if (personId === null) return;
    let cancelled = false;
    setLoading(true);
    setError(null);
    setProfile(null);
    setWorks([]);
    setKind("all");
    setSort("popularity");
    setBioOpen(false);
    loadPerson(personId)
      .then((result) => {
        if (cancelled) return;
        setProfile(result.profile);
        setWorks(result.works);
        setLoading(false);
      })
      .catch((reason: unknown) => {
        if (cancelled) return;
        setError(reason instanceof Error ? reason.message : "no pude cargar la filmografía");
        setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [personId]);

  useEffect(() => {
    if (personId === null) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") closePerson();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [personId, closePerson]);

  const visible = useMemo(() => {
    const filtered = works.filter((work) => kind === "all" || work.kind === kind);
    return [...filtered].sort((a, b) => {
      if (sort === "date") return (b.date || "0000").localeCompare(a.date || "0000");
      return b.popularity - a.popularity;
    });
  }, [works, kind, sort]);

  if (personId === null) return null;

  const born = [profile?.birthday ? formatBirthday(profile.birthday) : "", profile?.place ?? ""]
    .filter(Boolean)
    .join(" · ");
  const biography = profile?.biography ?? "";

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={profile?.name ?? "Filmografía"}
      className="fixed inset-0 z-[60] flex items-center justify-center bg-black/75 p-4 backdrop-blur-md"
      onClick={closePerson}
    >
      <div
        className="flex max-h-[min(860px,92vh)] w-full max-w-5xl flex-col overflow-hidden rounded-2xl border border-white/10 bg-[#0c0c14] shadow-[0_30px_80px_rgba(0,0,0,0.65)]"
        onClick={(event) => event.stopPropagation()}
      >
        <div className="flex items-start gap-4 border-b border-white/8 px-6 py-5">
          <PersonAvatar
            name={profile?.name ?? ""}
            profile={profile?.profile ?? null}
            className="h-20 w-20"
          />
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-2">
              <h2 className="truncate text-[18px] font-semibold text-white">
                {profile?.name ?? (loading ? "Cargando…" : "Persona")}
              </h2>
              {profile && (
                <span className="shrink-0 rounded-full border border-white/10 px-2 py-0.5 text-[10px] uppercase tracking-wide text-indigo-200/80">
                  {personRole(profile.department)}
                </span>
              )}
            </div>
            {born && <p className="mt-1 text-[11.5px] text-white/45">{born}</p>}
            {biography && (
              <p className={`mt-2 max-w-3xl text-[12px] leading-relaxed text-white/55 ${bioOpen ? "" : "line-clamp-3"}`}>
                {biography}
              </p>
            )}
            {biography.length > 220 && (
              <button
                type="button"
                onClick={() => setBioOpen((open) => !open)}
                className="mt-1 text-[11px] text-indigo-300/80 hover:text-indigo-200"
              >
                {bioOpen ? "Ocultar biografía" : "Ver biografía"}
              </button>
            )}
            {error && <p className="mt-2 text-[12px] text-red-300/90">{error}</p>}
          </div>
          <button
            type="button"
            onClick={closePerson}
            aria-label="Cerrar filmografía"
            className="grid h-8 w-8 shrink-0 place-items-center rounded-full text-white/45 transition hover:bg-white/10 hover:text-white"
          >
            <CloseIcon className="h-3.5 w-3.5" />
          </button>
        </div>

        <div className="flex flex-wrap items-center gap-2 px-6 py-3">
          <Pill active={kind === "all"} label="Todos" onClick={() => setKind("all")} />
          <Pill active={kind === "movie"} label="Películas" onClick={() => setKind("movie")} />
          <Pill active={kind === "tv"} label="Series" onClick={() => setKind("tv")} />
          <span className="mx-1 h-4 w-px bg-white/10" />
          <Pill active={sort === "popularity"} label="Popularidad" onClick={() => setSort("popularity")} />
          <Pill active={sort === "date"} label="Fecha" onClick={() => setSort("date")} />
          {!loading && (
            <span className="ml-auto font-mono text-[11px] text-white/30">{visible.length}</span>
          )}
        </div>

        <div className="no-scrollbar min-h-0 flex-1 overflow-y-auto px-6 pb-6">
          {loading && (
            <div className="grid grid-cols-3 gap-3 sm:grid-cols-4 lg:grid-cols-6">
              {Array.from({ length: 12 }).map((_, index) => (
                <div key={index} className="aspect-[2/3] animate-pulse rounded-xl border border-white/5 bg-white/[0.035]" />
              ))}
            </div>
          )}
          {!loading && !error && visible.length === 0 && (
            <p className="py-10 text-center text-[12.5px] text-white/40">No hay títulos en esta filmografía.</p>
          )}
          {!loading && visible.length > 0 && (
            <div className="grid grid-cols-3 gap-x-3 gap-y-5 sm:grid-cols-4 lg:grid-cols-6">
              {visible.map((item) => (
                <MediaCard
                  key={item.key}
                  item={item}
                  className="w-full"
                  onOpen={() => openDetail(item)}
                />
              ))}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

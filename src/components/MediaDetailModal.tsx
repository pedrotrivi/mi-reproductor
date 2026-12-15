import { useEffect, useMemo, useState } from "react";
import {
  bestSource,
  groupByEpisode,
  hdrBadge,
  sourcesFor,
  type CatalogSource,
} from "../data/catalogSources";
import { useDiscoverSources } from "../hooks/useDiscoverSources";
import { pickAutoplay } from "../lib/autoplay";
import {
  audioOfCandidate,
  hdrOfRelease,
  magnetOf,
  qualityOfCandidate,
  sourceOfCandidate,
} from "../lib/candidateSource";
import { formatRuntime, formatTime } from "../lib/format";
import { dataSaverReason, effectiveQualityCap, qualityAlternatives, qualityKey } from "../lib/quality";
import { applyTorboxQuota, hashesOfUris } from "../lib/sourceQuota";
import { errorMessage, tauriAvailable } from "../lib/tauri";
import {
  listAccountHashes,
  queueUncachedSource,
  resolveSource,
  type SourceCandidate,
} from "../services/discover";
import { probeStreamAudio } from "../services/probe";
import type { EsCatalogMeta, VerifiedSource } from "../services/privateCatalog";
import { EsVerifyDialog, type EsVerifyJob } from "./EsVerifyDialog";
import {
  loadCast,
  loadDetails,
  loadFlatSeason,
  loadMovieSaga,
  loadRecommendations,
  loadSeason,
  loadSeasonList,
  type CatalogItem,
  type CastMember,
  type EpisodeInfo,
  type MovieSaga,
  type SeasonSummary,
} from "../services/tmdb";
import { playStream, useCatalogStore } from "../store/catalogStore";
import { usePlayerStore } from "../store/playerStore";
import { openSettings, useSettingsStore } from "../store/settingsStore";
import { PersonAvatar } from "./PersonFilmography";
import { TorboxSources } from "./TorboxSources";
import {
  BoltIcon,
  CheckIcon,
  ChevronRightIcon,
  CloseIcon,
  DatabaseIcon,
  PlayIcon,
  PlusIcon,
  StarIcon,
} from "./Icons";

const qualityText = (source: CatalogSource): string =>
  source.quality === "4K Remux" ? "4K REMUX" : source.quality.toUpperCase();

function providerOf(source: CatalogSource): "debrid" | "demo" | "direct" {
  const uri = source.uri.trim().toLowerCase();
  if (uri.startsWith("magnet:") || uri.startsWith("nebula://")) return "debrid";
  if (uri.startsWith("demo:")) return "demo";
  return "direct";
}

type ProviderTab = "all" | "catalog" | "torbox";

const PROVIDER_LABEL: Record<ProviderTab, string> = {
  all: "Todas",
  catalog: "Catálogo",
  torbox: "TorBox",
};

function ProviderTabs({
  active,
  catalogCount,
  torboxCount,
  torboxLoading,
  onPick,
}: {
  active: ProviderTab;
  catalogCount: number;
  torboxCount: number;
  torboxLoading: boolean;
  onPick: (tab: ProviderTab) => void;
}) {
  const counts: Record<ProviderTab, number> = {
    all: catalogCount + torboxCount,
    catalog: catalogCount,
    torbox: torboxCount,
  };
  return (
    <div className="mt-5 flex items-center gap-1.5">
      {(Object.keys(PROVIDER_LABEL) as ProviderTab[]).map((tab) => {
        const selected = tab === active;
        return (
          <button
            key={tab}
            type="button"
            onClick={() => onPick(tab)}
            className={`flex h-7 items-center gap-1.5 rounded-full border px-3 text-[10.5px] font-medium transition ${
              selected
                ? "border-indigo-400/40 bg-indigo-500/20 text-indigo-100"
                : "border-white/10 bg-white/[0.04] text-white/55 hover:bg-white/10 hover:text-white/85"
            }`}
          >
            {tab === "torbox" && <DatabaseIcon className="h-2.5 w-2.5" />}
            {PROVIDER_LABEL[tab]}
            <span className="font-mono text-[9px] text-white/35">
              {tab === "torbox" && torboxLoading ? "…" : counts[tab]}
            </span>
          </button>
        );
      })}
    </div>
  );
}

function SourceRow({ source, onPlay }: { source: CatalogSource; onPlay: () => void }) {
  const provider = providerOf(source);
  const hdr = hdrBadge(source.hdr);

  return (
    <button
      type="button"
      onClick={onPlay}
      title={provider === "demo" ? "Fuente de ejemplo (no reproduce)" : source.label}
      className="group flex w-full items-center gap-3 rounded-xl border border-white/[0.07] bg-white/[0.025] px-3 py-2.5 text-left transition hover:border-indigo-400/40 hover:bg-indigo-500/[0.09]"
    >
      <span
        className={`min-w-[4.6rem] shrink-0 rounded-md px-2 py-1 text-center font-mono text-[9.5px] font-bold uppercase tracking-wider ${
          source.quality === "4K Remux"
            ? "border border-indigo-300/30 bg-indigo-500/25 text-indigo-100"
            : "border border-white/10 bg-white/5 text-white/70"
        }`}
      >
        {qualityText(source)}
      </span>

      <div className="min-w-0 flex-1">
        <p className="truncate text-[12.5px] font-medium text-white/85 transition group-hover:text-white">
          {source.label}
        </p>
        <div className="mt-1 flex flex-wrap items-center gap-x-2 gap-y-1 text-[10.5px] text-white/40">
          {hdr && (
            <span className="rounded border border-violet-300/25 bg-violet-500/20 px-1 py-px text-[9px] font-bold uppercase tracking-wider text-violet-100">
              {hdr}
            </span>
          )}
          {!hdr && <span className="text-white/30">SDR</span>}
          <span className="text-white/25">·</span>
          <span className="text-white/60">{source.audio}</span>
          {source.audioCodec && <span className="text-white/35">{source.audioCodec}</span>}
          <span className="text-white/25">·</span>
          <span className="font-mono">{source.size}</span>
        </div>
      </div>

      {provider === "debrid" && (
        <span className="flex shrink-0 items-center gap-1 rounded-full border border-emerald-400/25 bg-emerald-500/15 px-2 py-0.5 text-[9.5px] font-semibold uppercase tracking-wide text-emerald-300">
          <BoltIcon className="h-2.5 w-2.5" />
          Debrid
        </span>
      )}
      {provider === "direct" && (
        <span className="shrink-0 rounded-full border border-white/10 bg-white/5 px-2 py-0.5 text-[9.5px] uppercase tracking-wide text-white/45">
          Proxy
        </span>
      )}
      {provider === "demo" && (
        <span className="shrink-0 rounded-full border border-amber-400/25 bg-amber-500/15 px-2 py-0.5 text-[9.5px] uppercase tracking-wide text-amber-200">
          Demo
        </span>
      )}

      <span className="grid h-8 w-8 shrink-0 place-items-center rounded-full border border-white/10 bg-white/5 text-white/70 transition group-hover:border-indigo-400/40 group-hover:bg-indigo-500/25 group-hover:text-white">
        <PlayIcon className="ml-0.5 h-3 w-3" />
      </span>
    </button>
  );
}

/**
 * Navegador de temporadas/episodios de una serie.
 *
 * Los episodios del catálogo aportan la fuente (tamaño, códec, enlace); TMDB
 * aporta el título, la sinopsis y la miniatura de cada capítulo. Si TMDB no
 * está configurado se muestran igualmente los episodios del catálogo.
 */
function SeasonBrowser({
  item,
  sources,
  onPlay,
}: {
  item: CatalogItem;
  sources: CatalogSource[];
  onPlay: (source: CatalogSource) => void;
}) {
  const seasons = useMemo(
    () =>
      [...new Set(sources.filter((source) => source.season && source.episode).map((source) => source.season!))].sort(
        (a, b) => a - b,
      ),
    [sources],
  );
  const [season, setSeason] = useState(seasons[0] ?? 1);
  useEffect(() => {
    if (!seasons.includes(season)) setSeason(seasons[0] ?? 1);
  }, [seasons, season]);

  // Reparto de episodios del catálogo: cuántos tiene cada temporada. Sirve
  // para situar una temporada "extra" dentro del listado plano de TMDB.
  const layout = useMemo(() => {
    const counts = new Map<number, number>();
    for (const source of sources) {
      if (!source.season || !source.episode) continue;
      counts.set(source.season, Math.max(counts.get(source.season) ?? 0, source.episode));
    }
    return [...counts.entries()]
      .sort((a, b) => a[0] - b[0])
      .map(([number, episodes]) => ({ season: number, episodes }));
  }, [sources]);

  const [meta, setMeta] = useState<EpisodeInfo[]>([]);
  useEffect(() => {
    let cancelled = false;
    setMeta([]);
    void (async () => {
      // Camino normal: TMDB publica esa temporada.
      const direct = await loadSeason(item.tmdbId, season);
      if (cancelled) return;
      if (direct.length > 0) {
        setMeta(direct);
        return;
      }
      // La carpeta reparte la serie en más temporadas que TMDB: se usa el
      // listado plano para que también haya miniaturas y sinopsis.
      const flat = await loadFlatSeason(item.tmdbId, layout, season);
      if (!cancelled) setMeta(flat);
    })();
    return () => {
      cancelled = true;
    };
  }, [item.tmdbId, season, layout]);

  // Fuentes del episodio agrupadas: si hay varias calidades, se usa la mejor.
  const byEpisode = useMemo(() => {
    const map = new Map<number, CatalogSource[]>();
    for (const source of sources) {
      if (source.season !== season || !source.episode) continue;
      map.set(source.episode, [...(map.get(source.episode) ?? []), source]);
    }
    return map;
  }, [sources, season]);

  const episodes = useMemo(() => {
    const numbers = new Set<number>(meta.map((entry) => entry.episodeNumber));
    for (const number of byEpisode.keys()) numbers.add(number);
    return [...numbers].sort((a, b) => a - b);
  }, [meta, byEpisode]);

  return (
    <div className="mt-6">
      <div className="mb-2 flex items-center justify-between">
        <h3 className="text-[10px] font-semibold uppercase tracking-[0.18em] text-white/45">Capítulos</h3>
        <span className="font-mono text-[10px] text-white/30">
          {seasons.length} {seasons.length === 1 ? "temporada" : "temporadas"}
        </span>
      </div>

      <div className="no-scrollbar -mx-1 mb-3 flex gap-1.5 overflow-x-auto px-1 pb-1">
        {seasons.map((number) => {
          const active = number === season;
          return (
            <button
              key={number}
              type="button"
              onClick={() => setSeason(number)}
              className={`flex h-7 shrink-0 items-center rounded-full border px-3 text-[10.5px] font-medium transition ${
                active
                  ? "border-indigo-400/40 bg-indigo-500/20 text-indigo-100"
                  : "border-white/10 bg-white/[0.04] text-white/55 hover:bg-white/10 hover:text-white/85"
              }`}
            >
              Temporada {number}
            </button>
          );
        })}
      </div>

      {episodes.length === 0 ? (
        <p className="rounded-xl border border-dashed border-white/10 bg-white/[0.02] px-4 py-5 text-center text-[11.5px] text-white/40">
          Esta temporada no tiene episodios en el catálogo.
        </p>
      ) : (
        <div className="flex flex-col gap-1.5">
          {episodes.map((number) => {
            const info = meta.find((entry) => entry.episodeNumber === number);
            const source = bestSource(byEpisode.get(number) ?? []);
            const label = info?.name ?? source?.label ?? `Episodio ${number}`;
            return (
              <div
                key={number}
                className="group flex items-center gap-3 rounded-xl border border-white/[0.07] bg-white/[0.02] p-2.5 transition hover:border-indigo-400/30 hover:bg-indigo-500/[0.06]"
              >
                <span className="relative aspect-video w-28 shrink-0 overflow-hidden rounded-lg border border-white/10 bg-white/[0.04]">
                  {info?.still ? (
                    <img
                      src={info.still}
                      alt=""
                      aria-hidden="true"
                      draggable={false}
                      loading="lazy"
                      className="h-full w-full object-cover"
                    />
                  ) : (
                    <span className="grid h-full w-full place-items-center font-mono text-[13px] font-bold text-white/20">
                      E{number}
                    </span>
                  )}
                  <span className="absolute left-1 top-1 rounded bg-black/70 px-1 py-px font-mono text-[9px] font-bold text-white/80">
                    E{number}
                  </span>
                </span>

                <div className="min-w-0 flex-1">
                  <p className="truncate text-[12.5px] font-medium text-white/85 transition group-hover:text-white">
                    {label}
                  </p>
                  {info?.overview ? (
                    <p className="mt-0.5 line-clamp-2 text-[10.5px] leading-relaxed text-white/40">
                      {info.overview}
                    </p>
                  ) : null}
                  <div className="mt-1 flex flex-wrap items-center gap-x-2 gap-y-1 text-[10px] text-white/35">
                    {source ? (
                      <>
                        <span
                          className={`rounded px-1 py-px font-mono text-[9px] font-bold uppercase tracking-wider ${
                            source.quality === "4K Remux"
                              ? "border border-indigo-300/30 bg-indigo-500/25 text-indigo-100"
                              : "border border-white/10 bg-white/5 text-white/65"
                          }`}
                        >
                          {qualityText(source)}
                        </span>
                        <span className="font-mono text-white/55">{source.size}</span>
                        {source.audioCodec && <span className="text-white/45">{source.audioCodec}</span>}
                        <span className="text-white/30">{source.audio}</span>
                      </>
                    ) : (
                      <span className="text-amber-300/50">Sin fuente en el catálogo</span>
                    )}
                  </div>
                </div>

                {source ? (
                  <button
                    type="button"
                    onClick={() => onPlay(source)}
                    aria-label={`Reproducir T${season} E${number}`}
                    className="grid h-8 w-8 shrink-0 place-items-center rounded-full border border-white/10 bg-white/5 text-white/70 transition hover:border-indigo-400/40 hover:bg-indigo-500/25 hover:text-white"
                  >
                    <PlayIcon className="ml-0.5 h-3 w-3" />
                  </button>
                ) : null}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

function CastStrip({ item }: { item: CatalogItem }) {
  const openPerson = useCatalogStore((state) => state.openPerson);
  const [cast, setCast] = useState<CastMember[]>([]);

  useEffect(() => {
    if (item.kind === "collection") {
      setCast([]);
      return;
    }
    let cancelled = false;
    setCast([]);
    loadCast(item)
      .then((rows) => {
        if (!cancelled) setCast(rows);
      })
      .catch(() => {
        if (!cancelled) setCast([]);
      });
    return () => {
      cancelled = true;
    };
  }, [item.key, item.kind, item.tmdbId]);

  if (cast.length === 0) return null;

  return (
    <div className="mt-5">
      <p className="mb-2 text-[11px] font-medium uppercase tracking-[0.14em] text-white/35">Reparto</p>
      <div className="no-scrollbar flex gap-3 overflow-x-auto pb-1">
        {cast.map((member) => (
          <button
            key={member.id}
            type="button"
            onClick={() => openPerson(member.id)}
            className="w-[68px] shrink-0 text-center"
          >
            <PersonAvatar name={member.name} profile={member.profile} className="mx-auto h-14 w-14" />
            <span className="mt-1 line-clamp-2 text-[10.5px] leading-tight text-white/75">{member.name}</span>
            {member.character && (
              <span className="line-clamp-1 text-[9.5px] text-white/35">{member.character}</span>
            )}
          </button>
        ))}
      </div>
    </div>
  );
}

/** Sección «Saga»: entregas de la colección de una película, en orden. */
function SagaStrip({ item }: { item: CatalogItem }) {
  const openDetail = useCatalogStore((state) => state.openDetail);
  const [saga, setSaga] = useState<MovieSaga | null>(null);

  useEffect(() => {
    if (item.kind !== "movie") {
      setSaga(null);
      return;
    }
    let cancelled = false;
    setSaga(null);
    void loadMovieSaga(item.tmdbId)
      .then((result) => {
        if (!cancelled && result) setSaga(result);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [item.tmdbId, item.kind]);

  if (!saga || saga.parts.length === 0) return null;

  return (
    <div className="mt-6">
      <div className="mb-2 flex items-center justify-between">
        <h3 className="text-[10px] font-semibold uppercase tracking-[0.18em] text-white/45">
          Saga: {saga.name}
        </h3>
        <span className="font-mono text-[10px] text-white/30">{saga.parts.length}</span>
      </div>
      <div className="flex flex-col gap-1">
        {saga.parts.map((part) => {
          const current = part.tmdbId === item.tmdbId;
          return (
            <button
              key={part.key}
              type="button"
              onClick={() => {
                if (!current) openDetail(part);
              }}
              className={`group flex items-center gap-3 rounded-lg border px-2 py-1.5 text-left transition ${
                current
                  ? "border-indigo-400/40 bg-indigo-500/15"
                  : "border-transparent hover:border-white/10 hover:bg-white/5"
              }`}
            >
              <span className="relative aspect-[2/3] w-9 shrink-0 overflow-hidden rounded-md border border-white/10 bg-white/5">
                {part.poster ? (
                  <img src={part.poster} alt="" draggable={false} className="h-full w-full object-cover" />
                ) : null}
              </span>
              <span className="min-w-0 flex-1">
                <span className={`block truncate text-[12.5px] ${current ? "text-white" : "text-white/80 group-hover:text-white"}`}>
                  {part.title}
                  {current && <span className="ml-2 text-[10px] uppercase tracking-wide text-indigo-300">Viendo</span>}
                </span>
                <span className="block text-[10.5px] text-white/35">
                  {[part.year, part.rating > 0 ? `★ ${part.rating.toFixed(1)}` : ""].filter(Boolean).join(" · ")}
                </span>
              </span>
              <ChevronRightIcon className="h-3.5 w-3.5 shrink-0 text-white/25" />
            </button>
          );
        })}
      </div>
    </div>
  );
}

/** Fila compacta «También te puede gustar» al final de la ficha. */
function RecommendationStrip({ item }: { item: CatalogItem }) {
  const openDetail = useCatalogStore((state) => state.openDetail);
  const [items, setItems] = useState<CatalogItem[]>([]);

  useEffect(() => {
    if (item.kind === "collection") {
      setItems([]);
      return;
    }
    let cancelled = false;
    setItems([]);
    void loadRecommendations(item).then((rows) => {
      if (!cancelled) setItems(rows);
    });
    return () => {
      cancelled = true;
    };
  }, [item.key, item.kind, item.tmdbId]);

  if (items.length === 0) return null;

  return (
    <div className="mt-6">
      <p className="mb-2 text-[11px] font-medium uppercase tracking-[0.14em] text-white/35">
        También te puede gustar
      </p>
      <div className="no-scrollbar flex gap-3 overflow-x-auto pb-1">
        {items.map((rec) => (
          <button
            key={rec.key}
            type="button"
            onClick={() => openDetail(rec)}
            className="w-[104px] shrink-0 text-left"
          >
            <span className="relative block aspect-[2/3] w-full overflow-hidden rounded-lg border border-white/10 bg-white/5">
              {rec.poster ? (
                <img src={rec.poster} alt="" draggable={false} loading="lazy" className="h-full w-full object-cover" />
              ) : null}
            </span>
            <span className="mt-1.5 block">
              <span className="line-clamp-2 text-[11px] leading-tight text-white/75">{rec.title}</span>
              <span className="mt-0.5 block text-[9.5px] text-white/35">
                {[rec.year, rec.rating > 0 ? `★ ${rec.rating.toFixed(1)}` : ""].filter(Boolean).join(" · ")}
              </span>
            </span>
          </button>
        ))}
      </div>
    </div>
  );
}

export function MediaDetailModal() {
  const detail = useCatalogStore((state) => state.detail);
  const closeDetail = useCatalogStore((state) => state.closeDetail);
  const catalog = useCatalogStore((state) => state.catalog);
  const nebulaForTitle = useCatalogStore((state) =>
    detail ? state.nebulaByTmdb[detail.tmdbId] : undefined,
  );
  const loadNebulaTitle = useCatalogStore((state) => state.loadNebulaTitle);
  const continueList = useCatalogStore((state) => state.continueList);
  const watchlist = useCatalogStore((state) => state.watchlist);
  const toggleWatchlist = useCatalogStore((state) => state.toggleWatchlist);
  const openDetail = useCatalogStore((state) => state.openDetail);
  const setInputOpen = usePlayerStore((state) => state.setInputOpen);

  const [runtime, setRuntime] = useState<number | undefined>(undefined);

  useEffect(() => {
    setRuntime(detail?.runtime);
    if (!detail) return;
    let cancelled = false;
    void loadDetails(detail).then((info) => {
      if (!cancelled && info.runtime) setRuntime(info.runtime);
    });
    return () => {
      cancelled = true;
    };
  }, [detail]);

  useEffect(() => {
    if (!detail || detail.kind === "collection") return;
    void loadNebulaTitle(detail.tmdbId);
  }, [detail, loadNebulaTitle]);

  useEffect(() => {
    if (!detail) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        if (useCatalogStore.getState().personId !== null) return;
        closeDetail();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [detail, closeDetail]);

  const sources = useMemo(() => {
    if (!detail) return [];
    const base = sourcesFor(detail.tmdbId, catalog);
    const extra = nebulaForTitle ?? [];
    if (extra.length === 0) return base;
    const seen = new Set(base.map((source) => source.uri));
    return [...base, ...extra.filter((source) => !seen.has(source.uri))];
  }, [detail, catalog, nebulaForTitle]);

  // Una serie con episodios se navega por temporada/episodio; una película o un
  // título sin episodios sigue mostrando la lista plana de siempre.
  const groups = useMemo(
    () => (detail?.kind === "tv" ? groupByEpisode(sources) : []),
    [detail?.kind, sources],
  );
  const [episodeId, setEpisodeId] = useState<string | null>(null);
  useEffect(() => setEpisodeId(null), [detail?.key]);

  // Temporadas con episodios en el catálogo: activan la vista de serie.
  const seasonNumbers = useMemo(() => {
    const set = new Set<number>();
    for (const source of sources) {
      if (source.season && source.episode) set.add(source.season);
    }
    return [...set].sort((a, b) => a - b);
  }, [sources]);

  // En una serie, el botón grande arranca el primer episodio disponible.
  const firstEpisode = useMemo(() => {
    if (detail?.kind !== "tv") return null;
    const episodes = sources.filter((source) => source.season && source.episode);
    if (episodes.length === 0) return null;
    const first = [...episodes].sort(
      (a, b) => (a.season ?? 0) - (b.season ?? 0) || (a.episode ?? 0) - (b.episode ?? 0),
    )[0];
    return (
      bestSource(
        episodes.filter(
          (source) => source.season === first.season && source.episode === first.episode,
        ),
      ) ?? first
    );
  }, [detail?.kind, sources]);

  // Packs y enlaces sueltos (sin número de episodio) de una serie.
  const extras = useMemo(
    () => sources.filter((source) => !source.season || !source.episode),
    [sources],
  );

  // --- TorBox (discover) ---------------------------------------------------
  const player = useSettingsStore((state) => state.settings.player);
  const patchSettings = useSettingsStore((state) => state.patch);
  const audioLang = player.audioLang;
  const autoplay = player.autoplayBestEs;
  /** Techo de resolución del Modo Ahorro de Datos (ver `lib/quality`). */
  const cap = effectiveQualityCap(player);
  const savingActive = cap !== "auto";
  const tmdbReady = useSettingsStore((state) => state.secrets.tmdb?.configured === true);
  const torboxReady = useSettingsStore((state) => state.secrets.torbox?.configured === true);

  const [providerTab, setProviderTab] = useState<ProviderTab>("all");
  /** Temporada/episodio que consulta TorBox (independiente del catálogo). */
  const [torboxSeason, setTorboxSeason] = useState(1);
  const [torboxEpisode, setTorboxEpisode] = useState(1);
  const [torboxSeasons, setTorboxSeasons] = useState<SeasonSummary[]>([]);
  const [resolvingHash, setResolvingHash] = useState<string | null>(null);
  const [queuedSources, setQueuedSources] = useState<Record<string, string>>({});
  const [torboxNotice, setTorboxNotice] = useState<string | null>(null);
  /** Fuente cuyo audio se está sondeando (`ffprobe` o libmpv). */
  const [verifyingHash, setVerifyingHash] = useState<string | null>(null);
  /** Confirmación compacta con las pistas reales (español sin región). */
  const [verifyJob, setVerifyJob] = useState<EsVerifyJob | null>(null);
  /** Resultado del alta automática o confirmada. */
  const [verifyNotice, setVerifyNotice] = useState<string | null>(null);
  /** Hashes que ya están en la cuenta de TorBox (`mylist`). */
  const [accountHashes, setAccountHashes] = useState<string[]>([]);

  // Sin claves (o fuera de la app) no se lanza la búsqueda: el panel explica
  // qué falta en vez de enseñar un error de red.
  const discoverEnabled =
    detail !== null && detail.kind !== "collection" && tmdbReady && torboxReady && tauriAvailable();

  const discover = useDiscoverSources({
    item: detail,
    season: torboxSeason,
    episode: torboxEpisode,
    audioLang,
    enabled: discoverEnabled,
  });

  // Hashes de `mylist`: se cargan al abrir la ficha y al pulsar «actualizar».
  useEffect(() => {
    if (!detail || !torboxReady || !tauriAvailable()) {
      setAccountHashes([]);
      return;
    }
    let cancelled = false;
    void listAccountHashes().then((hashes) => {
      if (!cancelled) setAccountHashes(hashes);
    });
    return () => {
      cancelled = true;
    };
    // `detail?.key` reconstruye la lista al cambiar de título; `torboxReady`
    // cuando se conecta la cuenta sin reiniciar la app.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [detail?.key, torboxReady]);

  // Hashes ya presentes en el catálogo (fuentes propias / DMM importadas) más
  // los de la cuenta. Se excluyen ANTES de contar para el cupo.
  const knownHashes = useMemo(() => {
    // El hash puede venir en la URI (magnet) o guardado aparte por el alta
    // verificada; `hashOfUri` acepta el hex suelto igual que el magnet.
    const set = hashesOfUris(
      sources.flatMap((source) => [source.uri, source.infoHash ?? ""]),
    );
    // Un magnet importado puede traer el hash en mayúsculas: ya va normalizado.
    for (const hash of accountHashes) {
      const clean = hash.trim().toLowerCase();
      if (clean) set.add(clean);
    }
    return set;
  }, [sources, accountHashes]);

  // Cupo solo para discover: las fuentes del catálogo siguen sin recortarse.
  const torboxQuota = useMemo(
    () => applyTorboxQuota(discover.report?.candidates ?? [], knownHashes),
    [discover.report, knownHashes],
  );

  /**
   * Menú de calidad del OSD: se guardan las mejores fuentes por resolución del
   * episodio que se va a reproducir (catálogo + TorBox) para poder cambiar de
   * calidad en el reproductor sin volver a buscar.
   */
  useEffect(() => {
    if (!detail) return;
    const season = detail.kind === "tv" ? torboxSeason : undefined;
    const episode = detail.kind === "tv" ? torboxEpisode : undefined;
    usePlayerStore.getState().setAlternatives(
      qualityAlternatives({
        catalog: sourcesFor(detail.tmdbId, useCatalogStore.getState().catalog),
        candidates: discover.report?.candidates ?? [],
        season,
        episode,
      }),
      qualityKey(detail.key, season, episode),
    );
    // `detail` cambia de identidad al abrir otra ficha; `torboxSeason/Episode`
    // cuando el panel de fuentes pide otro capítulo.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [detail?.key, discover.report, torboxSeason, torboxEpisode]);
  // Temporadas reales de TMDB para el selector del panel TorBox.
  useEffect(() => {
    if (!detail || detail.kind !== "tv") {
      setTorboxSeasons([]);
      return;
    }
    let cancelled = false;
    void loadSeasonList(detail.tmdbId).then((list) => {
      if (!cancelled) setTorboxSeasons(list);
    });
    return () => {
      cancelled = true;
    };
  }, [detail?.tmdbId, detail?.kind]);

  // Al abrir otra ficha: pestaña «Todas» y el primer episodio que ya tenga el
  // catálogo (o S01E01 si el título aún no tiene fuentes propias).
  useEffect(() => {
    setProviderTab("all");
    setTorboxNotice(null);
    setResolvingHash(null);
    setVerifyJob(null);
    setVerifyNotice(null);
    setVerifyingHash(null);
    if (!detail) return;
    const first = useCatalogStore
      .getState()
      .sourcesOf(detail)
      .filter((source) => source.season && source.episode)
      .sort((a, b) => (a.season ?? 0) - (b.season ?? 0) || (a.episode ?? 0) - (b.episode ?? 0))[0];
    setTorboxSeason(first?.season ?? 1);
    setTorboxEpisode(first?.episode ?? 1);
    // Solo al cambiar de ficha: los cambios de temporada los manda el panel.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [detail?.key]);

  if (!detail) return null;

  const activeGroup = groups.find((group) => group.id === episodeId) ?? groups[0];
  const visible = groups.length > 0 && activeGroup ? activeGroup.sources : sources;
  // El prefijo S01E04 sobra cuando ya hay un selector de episodio encima.
  const display = (source: CatalogSource): CatalogSource =>
    groups.length > 0
      ? { ...source, label: source.label.replace(/^S\d{1,2}E\d{1,3}\s*·\s*/i, "") }
      : source;

  const best = bestSource(visible);
  const progress = continueList.find((entry) => entry.key === detail.key);
  const resumeFor = (source: { season?: number; episode?: number }): number | undefined => {
    if (!progress) return undefined;
    if (progress.season && source.season && progress.season !== source.season) return undefined;
    if (progress.episode && source.episode && progress.episode !== source.episode) return undefined;
    if (progress.lastPosition > 5) return progress.lastPosition;
    if (progress.resumeRatio && progress.resumeRatio > 0.02 && progress.resumeRatio < 0.96) {
      usePlayerStore.setState({ pendingRatio: progress.resumeRatio });
    }
    return undefined;
  };
  const saved = watchlist.some((entry) => entry.key === detail.key);
  const image = detail.backdrop ?? detail.poster;
  const isCollection = detail.kind === "collection";
  const parts: CatalogItem[] = detail.parts ?? [];

  const start = (source: CatalogSource, resume?: number) => {
    void playStream(detail, source, resume);
  };

  // Mejor candidato de TorBox: primero los cacheados (reproducen al instante).
  const torboxCandidates = torboxQuota.visible;
  const torboxHidden = torboxQuota.excluded + torboxQuota.overQuota;
  const topTorbox = torboxCandidates.find((candidate) => candidate.cached) ?? torboxCandidates[0] ?? null;
  const catalogBest = firstEpisode ?? best;
  /**
   * Con el Modo Ahorro activo el botón grande solo ofrece lo que cabe en el
   * techo: mejor fuente en castellano ≤ límite, ligera antes que remux.
   */
  const capPick = savingActive
    ? pickAutoplay({
        catalog: sources,
        candidates: discover.report?.candidates ?? [],
        season: detail.kind === "tv" ? torboxSeason : undefined,
        episode: detail.kind === "tv" ? torboxEpisode : undefined,
        cap,
      })
    : null;
  const primaryLabel = savingActive
    ? `Reproducir · ${cap} (Ahorro)`
    : catalogBest
      ? firstEpisode
        ? `Reproducir · T${firstEpisode.season} E${firstEpisode.episode}`
        : progress
          ? `Reanudar en ${formatTime(progress.lastPosition)}`
          : `Reproducir · ${best?.quality ?? ""}`
      : topTorbox
        ? `Reproducir · ${topTorbox.quality} · TorBox`
        : null;

  /**
   * Resuelve el hash en TorBox (solo caché), igual que un magnet del catálogo:
   * el spinner sustituye al botón de play de esa fila y, si TorBox responde
   * `NOT_CACHED` o falla el CDN, se avisa con el toast de la app sin cerrar la
   * lista (se puede elegir otra fuente al instante).
   */
  const playTorbox = async (candidate: SourceCandidate): Promise<void> => {
    if (resolvingHash) return;
    setTorboxNotice(null);
    if (candidate.directUrl) {
      const source: CatalogSource = {
        id: `direct-${candidate.directUrl}`,
        label: candidate.title,
        quality: qualityOfCandidate(candidate.quality),
        hdr: hdrOfRelease(candidate.title),
        audio: audioOfCandidate(candidate.audio),
        size: candidate.size,
        uri: candidate.directUrl,
        season: detail.kind === "tv" ? torboxSeason : undefined,
        episode: detail.kind === "tv" ? torboxEpisode : undefined,
      };
      start(source, resumeFor(source));
      return;
    }
    setResolvingHash(candidate.infoHash);
    try {
      const resolved = await resolveSource(candidate.infoHash, true, {
        season: detail.kind === "tv" ? torboxSeason : undefined,
        episode: detail.kind === "tv" ? torboxEpisode : undefined,
        sourceType: candidate.sourceType,
        nzbUrl: candidate.nzbUrl,
      });
      // La fuente lleva los metadatos del catálogo: así «continuar viendo» y
      // el historial guardan el título y el episodio correctos.
      const source: CatalogSource = {
        id: `torbox-${candidate.infoHash}`,
        label: candidate.title,
        quality: qualityOfCandidate(candidate.quality),
        hdr: hdrOfRelease(candidate.title),
        audio: audioOfCandidate(candidate.audio),
        size: candidate.size || resolved.sizeLabel,
        uri: resolved.url,
        season: detail.kind === "tv" ? torboxSeason : undefined,
        episode: detail.kind === "tv" ? torboxEpisode : undefined,
      };
      start(source, resumeFor(source));
    } catch (reason) {
      const text = errorMessage(reason, "no pude resolver la fuente en TorBox");
      setTorboxNotice(text);
      useCatalogStore.getState().setNotice(text);
    } finally {
      setResolvingHash(null);
    }
  };

  const queueTorbox = async (candidate: SourceCandidate): Promise<void> => {
    if (queuedSources[candidate.infoHash]) return;
    setQueuedSources((current) => ({ ...current, [candidate.infoHash]: "Descargando..." }));
    setTorboxNotice(null);
    try {
      const queued = await queueUncachedSource(candidate);
      setQueuedSources((current) => ({ ...current, [candidate.infoHash]: queued.label }));
    } catch (reason) {
      setQueuedSources((current) => {
        const next = { ...current };
        delete next[candidate.infoHash];
        return next;
      });
      const text = errorMessage(reason, "no pude añadir la fuente a la cola");
      setTorboxNotice(text);
    }
  };

  /**
   * «Verificar ES y añadir al catálogo»: resuelve el enlace del candidato (si
   * aún no lo está), lee sus pistas de audio y lo guarda en el catálogo
   * privado. Con castellano claro el alta es directa; con «spa» sin región se
   * abre el diálogo para confirmar antes de tocar el catálogo.
   */
  const verifyEs = async (candidate: SourceCandidate): Promise<void> => {
    if (verifyingHash) return;
    const key = candidate.infoHash || candidate.directUrl || "direct";
    setVerifyingHash(key);
    setTorboxNotice(null);
    setVerifyNotice(null);
    try {
      const season = detail.kind === "tv" ? torboxSeason : undefined;
      const episode = detail.kind === "tv" ? torboxEpisode : undefined;
      const url = candidate.directUrl
        ? candidate.directUrl
        : (
            await resolveSource(candidate.infoHash, true, {
              season,
              episode,
              sourceType: candidate.sourceType,
              nzbUrl: candidate.nzbUrl,
            })
          ).url;
      const probe = await probeStreamAudio(url);
      // El enlace del debrid caduca; el magnet del torrent se resuelve de
      // nuevo al reproducir. En packs (varios episodios) no se puede saber qué
      // archivo es, así que se guarda el enlace ya resuelto.
      const stable = candidate.isPack ? null : magnetOf(candidate.infoHash, candidate.title);
      const source: VerifiedSource = {
        ...sourceOfCandidate(candidate, stable ?? url, { season, episode, size: candidate.size }),
        infoHash: candidate.infoHash || undefined,
      };
      const meta: EsCatalogMeta = {
        tmdbId: detail.tmdbId,
        mediaType: detail.kind === "tv" ? "tv" : "movie",
        title: detail.title,
        year: detail.year,
        poster: detail.poster,
        backdrop: detail.backdrop,
        overview: detail.overview,
        rating: detail.rating,
        imdbId: discover.report?.title.imdbId,
      };

      if (probe.status === "confirmed_es") {
        const result = await useCatalogStore.getState().addVerifiedSource({ ...meta, source });
        if (result.ok) setVerifyNotice(result.message);
        else setTorboxNotice(result.message);
        return;
      }
      setVerifyJob({ release: candidate.title, url, probe, source, meta });
    } catch (reason) {
      setTorboxNotice(errorMessage(reason, "no pude comprobar el audio de esa fuente"));
    } finally {
      setVerifyingHash(null);
    }
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={detail.title}
      onMouseDown={closeDetail}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-md"
    >
      <div
        onMouseDown={(event) => event.stopPropagation()}
        className="relative flex max-h-[90vh] w-[min(62rem,calc(100vw-2rem))] flex-col overflow-hidden rounded-2xl border border-white/10 bg-[#0b0b13] shadow-[0_40px_110px_rgba(0,0,0,0.85)]"
      >
        {/* Cabecera con backdrop */}
        <div className="relative h-52 w-full shrink-0 overflow-hidden">
          {image ? (
            <img
              src={image}
              alt=""
              aria-hidden="true"
              draggable={false}
              className={`h-full w-full ${detail.backdrop ? "object-cover object-top" : "scale-125 object-cover blur-md"}`}
            />
          ) : (
            <div className="h-full w-full bg-[radial-gradient(circle_at_25%_15%,rgba(99,102,241,0.4),transparent_60%),radial-gradient(circle_at_75%_80%,rgba(168,85,247,0.3),transparent_55%)]" />
          )}
          <div className="absolute inset-0 bg-gradient-to-t from-[#0b0b13] via-[#0b0b13]/60 to-transparent" />

          <button
            type="button"
            onClick={closeDetail}
            aria-label="Cerrar"
            className="pointer-events-auto absolute right-4 top-4 grid h-8 w-8 place-items-center rounded-full border border-white/15 bg-black/50 text-white/70 backdrop-blur-md transition hover:bg-red-600 hover:text-white"
          >
            <CloseIcon className="h-3.5 w-3.5" />
          </button>
        </div>

        {/* Ficha */}
        <div className="relative shrink-0 px-7">
          <div className="-mt-20 flex items-end gap-5">
            <div className="relative aspect-[2/3] w-[104px] shrink-0 overflow-hidden rounded-xl border border-white/15 bg-white/5 shadow-[0_18px_40px_rgba(0,0,0,0.7)]">
              {detail.poster ? (
                <img src={detail.poster} alt={detail.title} draggable={false} className="h-full w-full object-cover" />
              ) : (
                <div className="grid h-full w-full place-items-center bg-white/[0.04] text-lg font-black text-white/20">
                  {detail.title.slice(0, 2).toUpperCase()}
                </div>
              )}
            </div>

            <div className="min-w-0 flex-1 pb-1">
              <h2 className="text-balance text-[24px] font-bold leading-tight tracking-tight text-white">
                {detail.title}
              </h2>
              <div className="mt-1.5 flex flex-wrap items-center gap-x-2.5 gap-y-1 text-[11.5px] text-white/50">
                {detail.rating > 0 && (
                  <span className="flex items-center gap-1 font-semibold text-white/85">
                    <StarIcon className="h-3 w-3 text-amber-400" />
                    {detail.rating.toFixed(1)}
                  </span>
                )}
                {detail.year && <span>{detail.year}</span>}
                {runtime ? <span>{formatRuntime(runtime)}</span> : null}
                {detail.kind === "tv" && <span>Serie</span>}
                {isCollection && parts.length > 0 && <span>{parts.length} películas</span>}
                {sources.length > 0 && (
                  <span className="flex items-center gap-1 text-emerald-300/80">
                    <BoltIcon className="h-2.5 w-2.5" />
                    {sources.length} fuentes
                  </span>
                )}
              </div>
            </div>
          </div>
        </div>

        {/* Cuerpo */}
        <div className="no-scrollbar min-h-0 flex-1 overflow-y-auto px-7 pb-7 pt-4">
          {detail.overview && (
            <p className="max-w-[52rem] text-[12.5px] leading-relaxed text-white/55">{detail.overview}</p>
          )}

          <CastStrip item={detail} />

          <div className="mt-4 flex flex-wrap items-center gap-2">
            {primaryLabel && !isCollection && (
              <button
                type="button"
                title={savingActive ? (dataSaverReason(player) ?? undefined) : undefined}
                onClick={() => {
                  if (savingActive) {
                    if (capPick?.kind === "catalog") {
                      start(capPick.source, resumeFor(capPick.source));
                      return;
                    }
                    if (capPick?.kind === "remote") {
                      void playTorbox(capPick.candidate);
                      return;
                    }
                    setProviderTab("all");
                    setTorboxNotice(
                      `No hay ninguna fuente en castellano de ${cap} o menos. Elige una de la lista o sube el límite en Ajustes → Reproducción.`,
                    );
                    return;
                  }
                  if (autoplay) {
                    const hit = pickAutoplay({
                      catalog: sources,
                      candidates: discover.report?.candidates ?? [],
                      season: detail.kind === "tv" ? torboxSeason : undefined,
                      episode: detail.kind === "tv" ? torboxEpisode : undefined,
                    });
                    if (hit?.kind === "catalog") {
                      start(hit.source, resumeFor(hit.source));
                      return;
                    }
                    if (hit?.kind === "remote") {
                      void playTorbox(hit.candidate);
                      return;
                    }
                    setProviderTab("all");
                    setTorboxNotice(
                      "No hay castellano en caché (1080p o 2160p). Elige una fuente de la lista.",
                    );
                    return;
                  }
                  if (catalogBest) {
                    start(catalogBest, firstEpisode || !catalogBest ? undefined : resumeFor(catalogBest));
                  } else if (topTorbox) {
                    void playTorbox(topTorbox);
                  }
                }}
                disabled={resolvingHash !== null}
                className="flex h-10 items-center gap-2 rounded-full bg-gradient-to-r from-indigo-500 to-purple-600 px-5 text-[12.5px] font-semibold text-white shadow-[0_8px_24px_rgba(99,102,241,0.4)] transition hover:brightness-110 active:scale-[0.98] disabled:opacity-70"
              >
                {resolvingHash !== null && topTorbox?.infoHash === resolvingHash ? (
                  <span className="h-3.5 w-3.5 animate-spin rounded-full border-2 border-white/30 border-t-white" />
                ) : (
                  <PlayIcon className="h-3.5 w-3.5" />
                )}
                {primaryLabel}
              </button>
            )}
            {!isCollection && primaryLabel && (
              <button
                type="button"
                aria-pressed={autoplay}
                onClick={() => void patchSettings({ player: { ...player, autoplayBestEs: !autoplay } })}
                className={`flex h-10 items-center rounded-full border px-4 text-[12px] transition ${
                  autoplay
                    ? "border-emerald-300/40 bg-emerald-500/20 text-emerald-100"
                    : "border-white/10 bg-white/5 text-white/65 hover:bg-white/10 hover:text-white"
                }`}
              >
                Rápida
              </button>
            )}
            {!isCollection && (
              <button
                type="button"
                onClick={() => {
                  closeDetail();
                  setInputOpen(true);
                }}
                className="flex h-10 items-center gap-1.5 rounded-full border border-white/10 bg-white/5 px-4 text-[12px] text-white/65 transition hover:bg-white/10 hover:text-white"
              >
                Abrir otra fuente
              </button>
            )}
            <button
              type="button"
              onClick={() => toggleWatchlist(detail)}
              className={`flex h-10 items-center gap-1.5 rounded-full border px-4 text-[12px] transition ${
                saved
                  ? "border-indigo-400/40 bg-indigo-500/20 text-indigo-100"
                  : "border-white/10 bg-white/5 text-white/65 hover:bg-white/10 hover:text-white"
              }`}
            >
              {saved ? <CheckIcon className="h-3.5 w-3.5" /> : <PlusIcon className="h-3.5 w-3.5" />}
              {saved ? "En Mi Lista" : "Mi Lista"}
            </button>
          </div>

          <SagaStrip item={detail} />

          {isCollection ? (
            <div className="mt-6">
              <div className="mb-2 flex items-center justify-between">
                <h3 className="text-[10px] font-semibold uppercase tracking-[0.18em] text-white/45">
                  Películas de la saga
                </h3>
                <span className="font-mono text-[10px] text-white/30">{parts.length}</span>
              </div>
              <div className="flex flex-col gap-1">
                {parts.map((part) => (
                  <button
                    key={part.key}
                    type="button"
                    onClick={() => openDetail(part)}
                    className="group flex items-center gap-3 rounded-lg border border-transparent px-2 py-1.5 text-left transition hover:border-white/10 hover:bg-white/5"
                  >
                    <span className="relative aspect-[2/3] w-9 shrink-0 overflow-hidden rounded-md border border-white/10 bg-white/5">
                      {part.poster ? (
                        <img src={part.poster} alt="" draggable={false} className="h-full w-full object-cover" />
                      ) : null}
                    </span>
                    <span className="min-w-0 flex-1">
                      <span className="block truncate text-[12.5px] text-white/80 group-hover:text-white">
                        {part.title}
                      </span>
                      <span className="block text-[10.5px] text-white/35">
                        {[part.year, part.rating > 0 ? `★ ${part.rating.toFixed(1)}` : ""].filter(Boolean).join(" · ")}
                      </span>
                    </span>
                    <ChevronRightIcon className="h-3.5 w-3.5 shrink-0 text-white/25" />
                  </button>
                ))}
              </div>
            </div>
          ) : (
            <>
              <ProviderTabs
                active={providerTab}
                catalogCount={sources.length}
                torboxCount={torboxCandidates.length}
                torboxLoading={discover.loading}
                onPick={setProviderTab}
              />

              {/* Fuera de las pestañas: al añadir desde «Torbox» el aviso debe
                  verse igual, sin tener que cambiar a «Catálogo». */}
              {verifyNotice && (
                <p className="mt-3 rounded-lg border border-emerald-400/20 bg-emerald-950/30 px-3 py-2 text-[11px] leading-relaxed text-emerald-100/90">
                  {verifyNotice}
                </p>
              )}

              {providerTab !== "torbox" &&
                (detail.kind === "tv" && seasonNumbers.length > 0 ? (
                  <>
                    <SeasonBrowser
                      item={detail}
                      sources={sources}
                      onPlay={(source) => start(source)}
                    />
                    {extras.length > 0 && (
                      <div className="mt-5">
                        <h3 className="mb-2 text-[10px] font-semibold uppercase tracking-[0.18em] text-white/45">
                          Otras fuentes
                        </h3>
                        <div className="flex flex-col gap-1.5">
                          {extras.map((source) => (
                            <SourceRow
                              key={source.id}
                              source={display(source)}
                              onPlay={() => start(source)}
                            />
                          ))}
                        </div>
                      </div>
                    )}
                  </>
                ) : sources.length === 0 ? (
                  providerTab === "catalog" ? (
                    <div className="mt-6 rounded-xl border border-dashed border-white/10 bg-white/[0.02] px-4 py-6 text-center">
                      <p className="text-[12.5px] text-white/55">Este título aún no tiene fuentes en tu catálogo.</p>
                      <p className="mt-1 text-[11px] text-white/30">
                        Añádelas en <span className="font-mono text-white/45">src/data/catalogSources.ts</span> o carga
                        tu catálogo JSON desde Mi Lista.
                      </p>
                      <button
                        type="button"
                        onClick={() => {
                          closeDetail();
                          setInputOpen(true);
                        }}
                        className="mt-3 inline-flex h-9 items-center gap-1.5 rounded-full border border-indigo-400/30 bg-indigo-500/15 px-4 text-[11.5px] font-medium text-indigo-100 transition hover:bg-indigo-500/25"
                      >
                        <BoltIcon className="h-3 w-3" />
                        Abrir URL / Magnet
                      </button>
                    </div>
                  ) : null
                ) : (
                  <div className="mt-6">
                    <div className="mb-2 flex items-center justify-between">
                      <h3 className="text-[10px] font-semibold uppercase tracking-[0.18em] text-white/45">
                        {groups.length > 0 ? "Capítulos" : "Fuentes disponibles"}
                      </h3>
                      <span className="font-mono text-[10px] text-white/30">
                        {groups.length > 0 ? `${visible.length}/${sources.length}` : sources.length}
                      </span>
                    </div>

                    {groups.length > 1 && (
                      <div className="no-scrollbar -mx-1 mb-3 flex gap-1.5 overflow-x-auto px-1 pb-1">
                        {groups.map((group) => {
                          const active = group.id === activeGroup?.id;
                          return (
                            <button
                              key={group.id}
                              type="button"
                              onClick={() => setEpisodeId(group.id)}
                              className={`flex h-7 shrink-0 items-center gap-1.5 rounded-full border px-2.5 text-[10.5px] font-medium transition ${
                                active
                                  ? "border-indigo-400/40 bg-indigo-500/20 text-indigo-100"
                                  : "border-white/10 bg-white/[0.04] text-white/55 hover:bg-white/10 hover:text-white/85"
                              }`}
                            >
                              {group.label}
                              <span className="font-mono text-[9px] text-white/35">{group.sources.length}</span>
                            </button>
                          );
                        })}
                      </div>
                    )}

                    <div className="flex flex-col gap-1.5">
                      {visible.map((source) => (
                        <SourceRow
                          key={source.id}
                          source={display(source)}
                          onPlay={() => start(source, resumeFor(source))}
                        />
                      ))}
                    </div>
                  </div>
                ))}

              {providerTab !== "catalog" && (
                <TorboxSources
                  report={discover.report}
                  candidates={torboxCandidates}
                  hidden={torboxHidden}
                  loading={discover.loading}
                  error={
                    discover.error ??
                    (discoverEnabled
                      ? null
                      : "Conecta TMDB y TorBox en Ajustes → Servicios para buscar fuentes.")
                  }
                  onReload={() => {
                    // El cupo depende de mylist: también se refresca la cuenta.
                    if (torboxReady && tauriAvailable()) {
                      void listAccountHashes(true).then(setAccountHashes);
                    }
                    discover.reload();
                  }}
                  season={torboxSeason}
                  episode={torboxEpisode}
                  seasons={torboxSeasons}
                  onPickEpisode={(nextSeason, nextEpisode) => {
                    setTorboxNotice(null);
                    setTorboxSeason(nextSeason);
                    setTorboxEpisode(nextEpisode);
                  }}
                  resolvingHash={resolvingHash}
                  queueLabel={(hash) => queuedSources[hash] ?? null}
                  onPlay={(candidate) => void playTorbox(candidate)}
                  onQueue={(candidate) => void queueTorbox(candidate)}
                  onVerify={(candidate) => void verifyEs(candidate)}
                  verifyingHash={verifyingHash}
                  onOpenSettings={() => {
                    closeDetail();
                    openSettings("services");
                  }}
                  notice={torboxNotice}
                />
              )}
            </>
          )}

          <RecommendationStrip item={detail} />
        </div>
      </div>

      <EsVerifyDialog
        job={verifyJob}
        onClose={() => setVerifyJob(null)}
        onAdded={(message) => setVerifyNotice(message)}
      />
    </div>
  );
}

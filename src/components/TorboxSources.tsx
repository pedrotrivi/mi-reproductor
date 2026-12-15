import { useState } from "react";
import type { SourceCandidate, DiscoverReport } from "../services/discover";
import { BoltIcon, DatabaseIcon, PlayIcon, PlusIcon, RefreshIcon, ShieldIcon } from "./Icons";

interface TorboxSourcesProps {
  report: DiscoverReport | null;
  /** Candidatos ya filtrados: sin hashes del catálogo/mylist y con el cupo. */
  candidates: SourceCandidate[];
  /** Candidatos que el filtro dejó fuera (repetidos o por cupo). */
  hidden: number;
  loading: boolean;
  error: string | null;
  onReload: () => void;
  /** Series: temporada/episodio que se está consultando. */
  season: number;
  episode: number;
  seasons: Array<{ seasonNumber: number; episodeCount: number }>;
  onPickEpisode: (season: number, episode: number) => void;
  /** Hash que se está resolviendo ahora mismo (spinner en su fila). */
  resolvingHash: string | null;
  onPlay: (candidate: SourceCandidate) => void;
  /** Texto del botón de cola, por hash (`Descargando...` o `En cola (TorBox)`). */
  queueLabel: (hash: string) => string | null;
  onQueue: (candidate: SourceCandidate) => void;
  /** «Verificar ES y añadir al catálogo»: sondea el audio real de la fuente. */
  onVerify: (candidate: SourceCandidate) => void;
  /** Hash que se está sondeando ahora mismo (spinner en su botón ES). */
  verifyingHash: string | null;
  onOpenSettings: () => void;
  /** Aviso puntual de resolución (NOT_CACHED, fallo del CDN…). */
  notice?: string | null;
}

const AUDIO_STYLE: Record<string, string> = {
  ES: "border-emerald-400/50 bg-emerald-500/25 text-emerald-100",
  MULTI: "border-blue-400/50 bg-blue-500/25 text-blue-100",
  LAT: "border-amber-400/50 bg-amber-500/20 text-amber-100",
  VO: "border-white/15 bg-white/[0.06] text-white/55",
};

const AUDIO_LABEL: Record<string, string> = {
  ES: "ES",
  LAT: "LAT",
  MULTI: "MULTI",
  VO: "VO",
};

const AUDIO_TITLE: Record<string, string> = {
  ES: "Castellano",
  MULTI: "Multi-audio",
  LAT: "Español latino",
  VO: "Versión original",
};

const num = (value: number): string => (value >= 1000 ? `${Math.round(value / 100) / 10}k` : String(value));

const DEBRID_LABEL: Record<string, string> = {
  TORBOX: "TorBox",
  ALLDEBRID: "AllDebrid",
  DIRECT: "Direct",
};

function TorboxRow({
  candidate,
  resolving,
  disabled,
  verifying,
  queueLabel,
  onPlay,
  onQueue,
  onVerify,
}: {
  candidate: SourceCandidate;
  resolving: boolean;
  disabled: boolean;
  verifying: boolean;
  queueLabel: string | null;
  onPlay: () => void;
  onQueue: () => void;
  onVerify: () => void;
}) {
  const playable = Boolean(candidate.directUrl) || candidate.cached || candidate.debrid === "DIRECT";
  const debrid = DEBRID_LABEL[candidate.debrid ?? ""] ?? "";
  return (
    <button
      type="button"
      onClick={playable ? onPlay : undefined}
      disabled={disabled}
      title={candidate.title}
      className={`group flex w-full items-center gap-3 rounded-xl border border-white/[0.07] bg-white/[0.025] px-3 py-2.5 text-left transition hover:border-indigo-400/40 hover:bg-indigo-500/[0.09] disabled:cursor-default ${
        resolving ? "border-indigo-400/40 bg-indigo-500/[0.09]" : ""
      }`}
    >
      <span
        className={`min-w-[4.6rem] shrink-0 rounded-md px-2 py-1 text-center font-mono text-[9.5px] font-bold uppercase tracking-wider ${
          candidate.quality === "2160p"
            ? "border border-indigo-300/30 bg-indigo-500/25 text-indigo-100"
            : "border border-white/10 bg-white/5 text-white/70"
        }`}
      >
        {candidate.quality}
      </span>

      <div className="min-w-0 flex-1">
        <p className="truncate text-[12.5px] font-medium text-white/85 transition group-hover:text-white">
          {candidate.title}
        </p>
        <div className="mt-1 flex flex-wrap items-center gap-x-2 gap-y-1 text-[10.5px] text-white/40">
          <span
            title={AUDIO_TITLE[candidate.audio] ?? candidate.audio}
            className={`rounded border px-1 py-px text-[9px] font-bold uppercase tracking-wider ${
              AUDIO_STYLE[candidate.audio] ?? AUDIO_STYLE.VO
            }`}
          >
            {AUDIO_LABEL[candidate.audio] ?? candidate.audio}
          </span>
          {candidate.origin && (
            <span className="uppercase tracking-wide text-white/35">{candidate.origin}</span>
          )}
          <span className="font-mono">{candidate.size}</span>
          <span className="text-white/25">·</span>
          <span className="font-mono" title="Semillas">
            ▲ {num(candidate.seeders)}
          </span>
          {candidate.tracker && (
            <>
              <span className="text-white/25">·</span>
              <span className="uppercase tracking-wide">{candidate.tracker}</span>
            </>
          )}
          {candidate.isPack ? (
            <>
              <span className="text-white/25">·</span>
              <span className="text-amber-200/80">pack temporada</span>
            </>
          ) : (
            candidate.episodeMatch && (
              <>
                <span className="text-white/25">·</span>
                <span className="text-emerald-300/70">episodio exacto</span>
              </>
            )
          )}
        </div>
      </div>

      {candidate.cached ? (
        <span className="flex shrink-0 items-center gap-1 rounded-full border border-emerald-400/25 bg-emerald-500/15 px-2 py-0.5 text-[9.5px] font-semibold uppercase tracking-wide text-emerald-300">
          <BoltIcon className="h-2.5 w-2.5" />
          Cache
        </span>
      ) : (
        <span className="shrink-0 rounded-full border border-white/10 bg-white/5 px-2 py-0.5 text-[9.5px] uppercase tracking-wide text-white/35">
          Sin caché
        </span>
      )}

      {debrid && (
        <span className="shrink-0 rounded-full border border-indigo-400/20 bg-indigo-500/10 px-2 py-0.5 text-[9.5px] font-semibold uppercase tracking-wide text-indigo-200">
          {debrid}
        </span>
      )}

      {/* Verificar el audio real antes de darlo por castellano */}
      {playable && (
        <span
          role="button"
          tabIndex={0}
          aria-disabled={disabled}
          title="Verificar ES y añadir al catálogo: lee las pistas reales del archivo"
          onClick={(event) => {
            event.stopPropagation();
            event.preventDefault();
            if (!disabled && !verifying) onVerify();
          }}
          onKeyDown={(event) => {
            if (event.key === "Enter" || event.key === " ") {
              event.stopPropagation();
              event.preventDefault();
              if (!disabled && !verifying) onVerify();
            }
          }}
          className={`flex shrink-0 items-center gap-1 rounded-full border px-2 py-1 text-[9.5px] font-semibold uppercase tracking-wide transition ${
            verifying
              ? "border-indigo-400/50 bg-indigo-500/25 text-indigo-100"
              : "border-emerald-400/25 bg-emerald-500/10 text-emerald-200/85 hover:border-emerald-400/50 hover:bg-emerald-500/20 hover:text-emerald-100"
          } ${disabled && !verifying ? "cursor-default opacity-45" : ""}`}
        >
          {verifying ? (
            <span className="h-2.5 w-2.5 animate-spin rounded-full border-2 border-white/25 border-t-white" />
          ) : (
            <ShieldIcon className="h-2.5 w-2.5" />
          )}
          ES
        </span>
      )}

      {playable ? (
        <span className="grid h-8 w-8 shrink-0 place-items-center rounded-full border border-white/10 bg-white/5 text-white/70 transition group-hover:border-indigo-400/40 group-hover:bg-indigo-500/25 group-hover:text-white">
          {resolving ? (
            <span className="h-3 w-3 animate-spin rounded-full border-2 border-white/25 border-t-white" />
          ) : (
            <PlayIcon className="ml-0.5 h-3 w-3" />
          )}
        </span>
      ) : (
        <span
          role="button"
          tabIndex={0}
          onClick={(event) => {
            event.stopPropagation();
            if (!disabled && !queueLabel) onQueue();
          }}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              event.stopPropagation();
              if (!disabled && !queueLabel) onQueue();
            }
          }}
          className="shrink-0 rounded-full border border-amber-300/30 bg-amber-500/15 px-2 py-1 text-[9.5px] font-semibold uppercase tracking-wide text-amber-100"
        >
          {queueLabel ?? (
            <span className="inline-flex items-center gap-1">
              <PlusIcon className="h-2.5 w-2.5" />
              Descargar
            </span>
          )}
        </span>
      )}
    </button>
  );
}

/**
 * Candidatos de TorBox (TMDB → Torrentio → caché de TorBox) dentro de la ficha,
 * con el mismo lenguaje visual que las fuentes del catálogo.
 */
export function TorboxSources({
  report,
  candidates,
  hidden,
  loading,
  error,
  onReload,
  season,
  episode,
  seasons,
  onPickEpisode,
  resolvingHash,
  onPlay,
  queueLabel,
  onQueue,
  onVerify,
  verifyingHash,
  onOpenSettings,
  notice,
}: TorboxSourcesProps) {
  const current = seasons.find((entry) => entry.seasonNumber === season);
  const episodeCount = current?.episodeCount ?? 0;
  const [spanishOnly, setSpanishOnly] = useState(true);
  const shown = spanishOnly ? candidates.filter((candidate) => candidate.audio === "ES") : candidates;
  const hiddenLanguage = candidates.length - shown.length;
  // El contador de caché refleja lo visible, no el total que devolvió Torrentio.
  const cachedVisible = shown.filter((candidate) => candidate.cached).length;

  return (
    <div className="mt-6">
      <div className="mb-2 flex items-center justify-between gap-3">
        <div className="flex min-w-0 items-center gap-2">
          <DatabaseIcon className="h-3.5 w-3.5 shrink-0 text-indigo-300/70" />
          <h3 className="shrink-0 text-[10px] font-semibold uppercase tracking-[0.18em] text-white/45">
            TorBox
          </h3>
          {!loading && report && (
            <span className="truncate font-mono text-[10px] text-white/30">
              {report.title.name}
              {report.title.year ? ` · ${report.title.year}` : ""}
              {cachedVisible > 0 ? ` · ${cachedVisible} en caché` : ""}
            </span>
          )}
        </div>
        <div className="flex shrink-0 items-center gap-1.5">
        <button
          type="button"
          aria-pressed={spanishOnly}
          onClick={() => setSpanishOnly((value) => !value)}
          title="Muestra solo castellano y multi-audio. Si no hay, no rellena con VO ni latino"
          className={`h-6 rounded-full border px-2.5 text-[10px] font-semibold tracking-wide transition ${
            spanishOnly
              ? "border-emerald-400/40 bg-emerald-500/20 text-emerald-100"
              : "border-white/10 bg-white/[0.04] text-white/45 hover:text-white/80"
          }`}
        >
          Solo Castellano
        </button>
        <button
          type="button"
          onClick={onReload}
          disabled={loading}
          aria-label="Buscar de nuevo"
          className="grid h-6 w-6 shrink-0 place-items-center rounded-md text-white/40 transition hover:bg-white/10 hover:text-white disabled:opacity-40"
        >
          <RefreshIcon className={`h-3 w-3 ${loading ? "animate-spin" : ""}`} />
        </button>
        </div>
      </div>

      {seasons.length > 0 && (
        <div className="mb-2 flex flex-col gap-1.5">
          <div className="no-scrollbar -mx-1 flex gap-1.5 overflow-x-auto px-1 pb-0.5">
            {seasons.map((entry) => {
              const active = entry.seasonNumber === season;
              return (
                <button
                  key={entry.seasonNumber}
                  type="button"
                  onClick={() => onPickEpisode(entry.seasonNumber, 1)}
                  className={`flex h-7 shrink-0 items-center rounded-full border px-3 text-[10.5px] font-medium transition ${
                    active
                      ? "border-indigo-400/40 bg-indigo-500/20 text-indigo-100"
                      : "border-white/10 bg-white/[0.04] text-white/55 hover:bg-white/10 hover:text-white/85"
                  }`}
                >
                  Temporada {entry.seasonNumber}
                </button>
              );
            })}
          </div>
          {episodeCount > 0 && (
            <div className="no-scrollbar -mx-1 flex gap-1 overflow-x-auto px-1 pb-0.5">
              {Array.from({ length: episodeCount }, (_, index) => index + 1).map((number) => {
                const active = number === episode;
                return (
                  <button
                    key={number}
                    type="button"
                    onClick={() => onPickEpisode(season, number)}
                    className={`flex h-6 min-w-6 shrink-0 items-center justify-center rounded-md border px-1.5 font-mono text-[10px] transition ${
                      active
                        ? "border-indigo-400/40 bg-indigo-500/20 text-indigo-100"
                        : "border-white/10 bg-white/[0.03] text-white/45 hover:bg-white/10 hover:text-white/80"
                    }`}
                    title={`Episodio ${number}`}
                  >
                    {number}
                  </button>
                );
              })}
            </div>
          )}
        </div>
      )}

      {notice && (
        <p className="mb-2 rounded-lg border border-red-400/20 bg-red-950/30 px-3 py-2 text-[11px] text-red-200/85">
          {notice}
        </p>
      )}

      {loading ? (
        <div className="flex flex-col gap-1.5">
          {[0, 1, 2].map((index) => (
            <div
              key={index}
              className="flex animate-pulse items-center gap-3 rounded-xl border border-white/[0.05] bg-white/[0.02] px-3 py-2.5"
            >
              <span className="h-6 w-[4.6rem] shrink-0 rounded-md bg-white/5" />
              <div className="min-w-0 flex-1 space-y-1.5">
                <span className="block h-2.5 w-3/4 rounded bg-white/5" />
                <span className="block h-2 w-1/2 rounded bg-white/[0.04]" />
              </div>
              <span className="h-4 w-12 shrink-0 rounded-full bg-white/5" />
            </div>
          ))}
        </div>
      ) : error ? (
        <div className="rounded-xl border border-red-400/20 bg-red-950/30 px-4 py-4 text-center">
          <p className="text-[11.5px] text-red-200/85">{error}</p>
          <div className="mt-2 flex items-center justify-center gap-2">
            <button
              type="button"
              onClick={onReload}
              className="h-7 rounded-full border border-white/10 bg-white/5 px-3 text-[10.5px] text-white/70 transition hover:bg-white/10 hover:text-white"
            >
              Reintentar
            </button>
            <button
              type="button"
              onClick={onOpenSettings}
              className="h-7 rounded-full border border-amber-300/30 bg-amber-400/15 px-3 text-[10.5px] font-medium text-amber-100 transition hover:bg-amber-400/25"
            >
              Revisar servicios
            </button>
          </div>
        </div>
      ) : candidates.length === 0 ? (
        <p className="rounded-xl border border-dashed border-white/10 bg-white/[0.02] px-4 py-5 text-center text-[11.5px] text-white/40">
          {hidden > 0
            ? "Todo lo que devolvió Torrentio ya está en tu catálogo o se queda fuera del cupo por resolución."
            : "Torrentio no devolvió fuentes para este título. Prueba con otra temporada o episodio."}
        </p>
      ) : shown.length === 0 ? (
        <p className="rounded-xl border border-dashed border-white/10 bg-white/[0.02] px-4 py-5 text-center text-[11.5px] text-white/40">
          No hay fuentes en castellano — desactiva el filtro para ver multi, VO y latino
        </p>
      ) : (
        <div className="flex flex-col gap-1.5">
          {shown.map((candidate) => (
            <TorboxRow
              key={candidate.infoHash || candidate.directUrl}
              candidate={candidate}
              resolving={resolvingHash === candidate.infoHash}
              disabled={resolvingHash !== null}
              verifying={verifyingHash === (candidate.infoHash || candidate.directUrl || "direct")}
              queueLabel={queueLabel(candidate.infoHash)}
              onPlay={() => onPlay(candidate)}
              onQueue={() => onQueue(candidate)}
              onVerify={() => onVerify(candidate)}
            />
          ))}
          {hiddenLanguage > 0 && (
            <p className="mt-1 font-mono text-[9.5px] leading-relaxed text-white/25">
              {hiddenLanguage} {hiddenLanguage === 1 ? "fuente oculta" : "fuentes ocultas"} por Solo Castellano
            </p>
          )}
          {hidden > 0 && (
            <p className="mt-1 font-mono text-[9.5px] leading-relaxed text-white/25">
              {hidden} {hidden === 1 ? "fuente oculta" : "fuentes ocultas"} · ya en tu catálogo/cuenta o fuera
              del cupo (6 ES/MULTI · 2 VO/LAT por resolución)
            </p>
          )}
        </div>
      )}
    </div>
  );
}

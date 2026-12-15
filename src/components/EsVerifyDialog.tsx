/**
 * Diálogo de confirmación de «Verificar ES y añadir al catálogo».
 *
 * Muestra las pistas de audio que se encontraron de verdad en el archivo.
 * Si el estado es `confirmed_es` la ficha ya ha añadido la fuente sin abrir
 * esto; aquí se llega con `ambiguous_es` (español sin región) o desde la nube,
 * donde además hace falta indicar el TMDB ID porque el nombre del archivo no
 * lo dice.
 */

import { useEffect, useState } from "react";
import type { EsCatalogMeta, VerifiedSource } from "../services/privateCatalog";
import {
  channelsLabel,
  esStatusLabel,
  type EsAudioStatus,
  type StreamAudioProbe,
} from "../services/probe";
import { loadMovieItem, loadSeriesItem } from "../services/tmdb";
import { useCatalogStore } from "../store/catalogStore";
import { AlertIcon, CheckIcon, CloseIcon, DatabaseIcon, ShieldIcon } from "./Icons";

/** Todo lo que necesita el diálogo para poder dar de alta la fuente. */
export interface EsVerifyJob {
  /** Nombre del release, para que el usuario reconozca la fila pulsada. */
  release: string;
  /** Enlace ya resuelto que se sondeó (y el que se guardará). */
  url: string;
  probe: StreamAudioProbe;
  source: VerifiedSource;
  /** Metadatos TMDB; si faltan (nube y descargas), se piden aquí. */
  meta?: EsCatalogMeta;
}

const STATUS_STYLE: Record<EsAudioStatus, string> = {
  confirmed_es: "border-emerald-400/30 bg-emerald-500/15 text-emerald-100",
  ambiguous_es: "border-amber-400/30 bg-amber-500/15 text-amber-100",
  no_es: "border-red-400/30 bg-red-500/15 text-red-100",
};

const STATUS_HINT: Record<EsAudioStatus, string> = {
  confirmed_es:
    "La pista está etiquetada como castellano (España): se puede añadir sin dudar.",
  ambiguous_es:
    "La pista dice «spa» o «español» sin región. Comprueba el título de la pista antes de añadirla: podría ser latino.",
  no_es:
    "Ninguna pista es castellano (o solo hay latino). Esta fuente no se añade al catálogo.",
};

export function EsVerifyDialog({
  job,
  onClose,
  onAdded,
}: {
  job: EsVerifyJob | null;
  onClose: () => void;
  onAdded: (message: string) => void;
}) {
  const addVerifiedSource = useCatalogStore((state) => state.addVerifiedSource);
  const [tmdbId, setTmdbId] = useState("");
  const [kind, setKind] = useState<"movie" | "tv">("movie");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!job) return;
    setError(null);
    setBusy(false);
    setTmdbId(job.meta ? String(job.meta.tmdbId) : "");
    setKind(job.meta?.mediaType ?? "movie");
  }, [job]);

  useEffect(() => {
    if (!job) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [job, onClose]);

  if (!job) return null;

  const { probe } = job;
  const blocked = probe.status === "no_es";

  const confirm = async () => {
    if (busy || blocked) return;
    setBusy(true);
    setError(null);
    try {
      let meta = job.meta;
      if (!meta) {
        const id = Number(tmdbId);
        if (!Number.isFinite(id) || id <= 0) {
          throw new Error("indica el TMDB ID del título");
        }
        // La ficha de TMDB rellena título, año, carátula y sinopsis; si no hay
        // clave, `loadMovieItem`/`loadSeriesItem` devuelven una ficha mínima.
        const item =
          kind === "tv"
            ? await loadSeriesItem(Math.trunc(id), job.release)
            : await loadMovieItem(Math.trunc(id), job.release);
        meta = {
          tmdbId: item.tmdbId,
          mediaType: kind,
          title: item.title,
          year: item.year,
          poster: item.poster,
          backdrop: item.backdrop,
          overview: item.overview,
          rating: item.rating,
        };
      }
      const result = await addVerifiedSource({ ...meta, source: job.source });
      if (!result.ok) throw new Error(result.message);
      onAdded(result.message);
      onClose();
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setBusy(false);
    }
  };

  const input =
    "h-9 w-full rounded-xl border border-white/10 bg-black/40 px-3 text-[11.5px] text-white outline-none transition placeholder:text-white/25 focus:border-indigo-400/50";

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Verificar audio en castellano"
      className="fixed inset-0 z-[75] flex items-center justify-center bg-black/75 p-4 backdrop-blur-md"
      onClick={onClose}
      // Esta ficha vive dentro del modal de detalle, que se cierra en
      // `mousedown`: sin cortarlo aquí, pulsar cualquier botón del diálogo
      // cerraba el detalle entero y el click no llegaba a ejecutarse.
      onMouseDown={(event) => event.stopPropagation()}
    >
      <div
        onClick={(event) => event.stopPropagation()}
        onMouseDown={(event) => event.stopPropagation()}
        className="flex max-h-[min(640px,90vh)] w-full max-w-lg flex-col overflow-hidden rounded-2xl border border-white/10 bg-[#0c0c14] shadow-[0_30px_80px_rgba(0,0,0,0.65)]"
      >
        <div className="flex items-start gap-3 border-b border-white/8 px-5 py-4">
          <div className="grid h-9 w-9 shrink-0 place-items-center rounded-xl border border-white/10 bg-white/[0.04] text-indigo-200">
            <ShieldIcon className="h-4 w-4" />
          </div>
          <div className="min-w-0 flex-1">
            <h2 className="text-[14px] font-semibold text-white">Verificar audio en castellano</h2>
            <p className="mt-0.5 truncate text-[11px] text-white/45" title={job.release}>
              {job.release}
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Cerrar"
            className="grid h-8 w-8 shrink-0 place-items-center rounded-full text-white/45 transition hover:bg-white/10 hover:text-white"
          >
            <CloseIcon className="h-3.5 w-3.5" />
          </button>
        </div>

        <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4">
          <span
            className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-[10.5px] font-semibold ${STATUS_STYLE[probe.status]}`}
          >
            {blocked ? <AlertIcon className="h-3 w-3" /> : <CheckIcon className="h-3 w-3" />}
            {esStatusLabel(probe.status)}
          </span>
          <p className="mt-2 text-[11px] leading-relaxed text-white/45">{STATUS_HINT[probe.status]}</p>

          <ul className="mt-3 flex flex-col gap-1.5">
            {probe.tracks.map((track) => (
              <li
                key={track.index}
                className="flex items-center gap-2.5 rounded-xl border border-white/[0.07] bg-white/[0.025] px-3 py-2"
              >
                <span className="shrink-0 font-mono text-[10px] text-white/30">#{track.index}</span>
                <div className="min-w-0 flex-1">
                  <p className="truncate text-[11.5px] text-white/85">
                    {track.title || "(sin título de pista)"}
                  </p>
                  <p className="truncate font-mono text-[9.5px] uppercase tracking-wide text-white/35">
                    {[track.codecName || "—", channelsLabel(track.channels), track.language || "sin idioma"]
                      .filter(Boolean)
                      .join(" · ")}
                  </p>
                </div>
                <span
                  className={`shrink-0 rounded-full border px-2 py-0.5 text-[9px] font-bold uppercase tracking-wider ${
                    track.hasCastellano
                      ? "border-emerald-400/30 bg-emerald-500/15 text-emerald-200"
                      : "border-white/10 bg-white/5 text-white/35"
                  }`}
                >
                  {track.hasCastellano ? "ES" : "—"}
                </span>
              </li>
            ))}
          </ul>

          {!job.meta && !blocked && (
            <div className="mt-4 rounded-xl border border-white/[0.07] bg-white/[0.02] p-3">
              <p className="text-[11px] font-medium text-white/75">¿A qué título pertenece?</p>
              <p className="mt-0.5 text-[10.5px] leading-relaxed text-white/35">
                La nube no trae el TMDB ID: indícalo para guardar la fuente con su ficha.
              </p>
              <div className="mt-2 flex items-center gap-2">
                <input
                  value={tmdbId}
                  onChange={(event) => setTmdbId(event.target.value.replace(/[^\d]/g, ""))}
                  inputMode="numeric"
                  placeholder="TMDB ID"
                  aria-label="TMDB ID"
                  autoFocus
                  className={input}
                />
                <div className="flex shrink-0 rounded-lg border border-white/10 bg-black/30 p-0.5">
                  {(
                    [
                      { id: "movie", label: "Película" },
                      { id: "tv", label: "Serie" },
                    ] as const
                  ).map((option) => (
                    <button
                      key={option.id}
                      type="button"
                      onClick={() => setKind(option.id)}
                      aria-pressed={kind === option.id}
                      className={`h-8 rounded-md px-2.5 text-[10.5px] font-medium transition ${
                        kind === option.id
                          ? "bg-indigo-500/90 text-white"
                          : "text-white/50 hover:text-white/85"
                      }`}
                    >
                      {option.label}
                    </button>
                  ))}
                </div>
              </div>
            </div>
          )}

          {error && (
            <p className="mt-3 flex items-start gap-1.5 rounded-lg border border-red-400/20 bg-red-500/10 px-2.5 py-2 text-[10.5px] leading-relaxed text-red-200/90">
              <AlertIcon className="mt-px h-3 w-3 shrink-0" />
              {error}
            </p>
          )}
        </div>

        <div className="flex shrink-0 items-center justify-end gap-2 border-t border-white/8 px-5 py-3">
          <button
            type="button"
            onClick={onClose}
            className="h-9 rounded-full border border-white/10 bg-white/[0.04] px-4 text-[11.5px] font-medium text-white/70 transition hover:bg-white/10 hover:text-white"
          >
            Cerrar
          </button>
          {!blocked && (
            <button
              type="button"
              onClick={() => void confirm()}
              disabled={busy}
              className="flex h-9 items-center gap-1.5 rounded-full bg-gradient-to-r from-indigo-500/90 to-purple-600/90 px-4 text-[11.5px] font-semibold text-white shadow-[0_4px_14px_rgba(99,102,241,0.4)] transition hover:brightness-110 disabled:opacity-60"
            >
              <DatabaseIcon className="h-3.5 w-3.5" />
              {busy ? "Añadiendo…" : "Añadir al catálogo"}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}

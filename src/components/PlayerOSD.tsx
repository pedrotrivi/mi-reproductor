import type { ReactNode } from "react";
import { audioBadge, displayTitle, formatRemaining, formatTime, isHdr, prettyTitle, qualityLabel, techSubtitle } from "../lib/format";
import { cancelUpNext, useUpNextStore } from "../lib/upNext";
import { backToHome, playNextEpisode, useCatalogStore } from "../store/catalogStore";
import { seekBy, togglePause, usePlayerStore } from "../store/playerStore";
import { useSettingsStore } from "../store/settingsStore";
import { SeekBar } from "./SeekBar";
import { QualityMenu } from "./QualityMenu";
import { SpeedMenu } from "./SpeedMenu";
import { StatsPanel } from "./StatsPanel";
import { TrackPanel } from "./TrackPanel";
import { VolumeControl } from "./VolumeControl";
import {
  Back10Icon,
  BoltIcon,
  ChevronLeftIcon,
  ChevronRightIcon,
  ExitFullscreenIcon,
  Forward10Icon,
  FullscreenIcon,
  PauseIcon,
  PlayIcon,
  StatsIcon,
  SubtitlesIcon,
} from "./Icons";

interface PlayerOSDProps {
  hidden: boolean;
  onWake: () => void;
  fullscreen: boolean;
  onToggleFullscreen: () => void;
}

function Pill({
  children,
  tone = "glass",
  onClick,
  title,
}: {
  children: ReactNode;
  tone?: "glass" | "emerald" | "indigo";
  onClick?: () => void;
  title?: string;
}) {
  const tones = {
    glass: "border-white/10 bg-white/5 text-white/75 hover:bg-white/10 hover:text-white",
    emerald: "border-emerald-400/25 bg-emerald-500/10 text-emerald-200",
    indigo: "border-indigo-400/30 bg-indigo-500/15 text-indigo-200",
  } as const;

  const shared = `pointer-events-auto flex h-8 items-center gap-1.5 rounded-full border px-3 text-[11px] font-medium backdrop-blur-xl transition ${tones[tone]}`;

  if (onClick) {
    return (
      <button type="button" onClick={onClick} title={title} className={shared}>
        {children}
      </button>
    );
  }
  return (
    <span title={title} className={shared}>
      {children}
    </span>
  );
}

export function PlayerOSD({ hidden, onWake, fullscreen, onToggleFullscreen }: PlayerOSDProps) {
  const toggleFullscreen = onToggleFullscreen;

  const source = usePlayerStore((state) => state.source);
  const paused = usePlayerStore((state) => state.paused);
  const duration = usePlayerStore((state) => state.duration);
  const timePos = usePlayerStore((state) => state.timePos);
  const bufferPercent = usePlayerStore((state) => state.bufferPercent);
  const filename = usePlayerStore((state) => state.filename);
  const mediaTitle = usePlayerStore((state) => state.mediaTitle);
  const videoHeight = usePlayerStore((state) => state.videoHeight);
  const videoGamma = usePlayerStore((state) => state.videoGamma);
  const audioCodec = usePlayerStore((state) => state.audioCodec);
  const audioLang = usePlayerStore((state) => state.audioLang);
  const audioChannels = usePlayerStore((state) => state.audioChannels);
  const speakerLayout = useSettingsStore((state) => state.settings.player.speakerLayout);
  const changeSpeakerLayout = useSettingsStore((state) => state.setSpeakerLayout);
  const passthrough = speakerLayout === "passthrough";
  const trackMenuOpen = usePlayerStore((state) => state.trackMenuOpen);
  const statsOpen = usePlayerStore((state) => state.statsOpen);
  const setTrackMenuOpen = usePlayerStore((state) => state.setTrackMenuOpen);
  const setStatsOpen = usePlayerStore((state) => state.setStatsOpen);

  // Metadatos del catálogo: tienen prioridad sobre lo que deduce mpv.
  const playback = useCatalogStore((state) => state.playback);

  // La fuente (hoster, CDN o nombre del archivo) nunca se muestra al
  // reproducir: solo el título, la temporada/episodio y el año.
  const rawName = displayTitle(mediaTitle, filename, source);
  const title = playback?.item.title || prettyTitle(rawName) || "Sin título";
  const episodeTag =
    playback?.source.season && playback.source.episode
      ? `T${playback.source.season} · E${playback.source.episode}`
      : null;
  const subtitle = playback
    ? [episodeTag, playback.item.year].filter(Boolean).join(" · ")
    : techSubtitle(rawName);
  // Serie con más episodios en el catálogo: ofrecer el salto al siguiente.
  const cue = useUpNextStore((state) => state.cue);
  const canNext = Boolean(playback?.item.kind === "tv" && playback.source.season && playback.source.episode);
  const quality = playback
    ? playback.source.quality === "4K Remux"
      ? "4K"
      : playback.source.quality
    : qualityLabel(videoHeight, videoGamma);
  const hdr = playback ? playback.source.hdr !== "SDR" : isHdr(videoGamma);
  const audio = playback ? playback.source.audio : audioBadge(audioLang, audioCodec, audioChannels);
  const hdrLabel = playback?.source.hdr === "Dolby Vision" ? "DV" : "HDR";

  const buffering = duration > 0 && !paused && bufferPercent < 100;

  const chrome = `transition-all duration-300 ease-out ${
    hidden ? "pointer-events-none -translate-y-2 opacity-0" : "translate-y-0 opacity-100"
  }`;

  return (
    <>
      {/* ---------- Barra superior ---------- */}
      <header
        className={`absolute inset-x-0 top-0 z-20 bg-gradient-to-b from-black/85 via-black/40 to-transparent pb-16 ${chrome}`}
        data-tauri-drag-region
        onMouseMove={onWake}
      >
        <div className="flex items-start justify-between gap-6 px-8 pt-11">
          <div className="flex min-w-0 items-start gap-3" data-tauri-drag-region>
            <button
              type="button"
              onClick={() => void backToHome()}
              className="pointer-events-auto flex h-9 shrink-0 items-center gap-1.5 rounded-full border border-white/10 bg-white/5 pl-2 pr-3.5 text-xs font-medium text-white/80 backdrop-blur-xl transition hover:bg-white/10 hover:text-white"
            >
              <ChevronLeftIcon className="h-4 w-4" />
              Volver
            </button>

            <div className="min-w-0" data-tauri-drag-region>
              <div className="flex items-center gap-2" data-tauri-drag-region>
                <h1
                  className="truncate text-[19px] font-semibold leading-tight tracking-tight text-white drop-shadow"
                  title={filename || title}
                >
                  {title}
                </h1>
                {hdr && (
                  <span className="shrink-0 rounded-md border border-indigo-400/30 bg-indigo-500/15 px-1.5 py-0.5 text-[9px] font-bold uppercase tracking-wider text-indigo-200">
                    {hdrLabel}
                  </span>
                )}
                {quality && !hdr && (
                  <span className="shrink-0 rounded-md border border-white/10 bg-white/5 px-1.5 py-0.5 text-[9px] font-bold uppercase tracking-wider text-white/60">
                    {quality}
                  </span>
                )}
              </div>
              {subtitle && (
                <p className="mt-0.5 truncate text-[11.5px] text-white/45" title={subtitle}>
                  {subtitle}
                </p>
              )}
            </div>
          </div>

          <div className="flex shrink-0 flex-wrap items-center justify-end gap-2">
            {canNext && (
              <Pill
                tone="indigo"
                onClick={() => void playNextEpisode()}
                title="Buscar y reproducir el siguiente episodio en castellano, con la misma calidad"
              >
                Siguiente episodio
                <ChevronRightIcon className="h-3.5 w-3.5" />
              </Pill>
            )}
            {quality && (
              <Pill tone="glass" title="Resolución del vídeo">
                <span className="h-1.5 w-1.5 rounded-full bg-indigo-400" />
                {quality}
              </Pill>
            )}

            <Pill tone={passthrough ? "indigo" : "glass"}
              onClick={() => void changeSpeakerLayout(passthrough ? "auto" : "passthrough")}
              title={
                passthrough
                  ? "Passthrough activo: bitstream al receptor (clic para volver a PCM)"
                  : "Audio PCM (clic para activar el passthrough)"
              }
            >
              <span className={`h-1.5 w-1.5 rounded-full ${passthrough ? "bg-indigo-400" : "bg-white/30"}`} />
              {audio || "Audio —"}
              <span className="ml-1 rounded px-1 py-px font-mono text-[9px] tracking-wide opacity-70">
                {passthrough ? "SPDIF" : "PCM"}
              </span>
            </Pill>

            {buffering && (
              <Pill tone="emerald" title="Búfer de reproducción">
                <BoltIcon className="h-3 w-3" />
                {`Buffer ${bufferPercent.toFixed(0)}%`}
              </Pill>
            )}
          </div>
        </div>
      </header>

      {cue && (
        <div className="pointer-events-auto absolute bottom-28 right-8 z-30 w-[min(22rem,calc(100vw-3rem))] rounded-2xl border border-white/10 bg-[#0d0d16]/90 p-4 shadow-[0_18px_50px_rgba(0,0,0,0.55)] backdrop-blur-xl">
          <p className="text-[10px] font-semibold uppercase tracking-[0.16em] text-white/40">A continuación</p>
          <p className="mt-1 text-[15px] font-semibold text-white">{cue.label}</p>
          <p className="mt-0.5 text-[12px] text-white/50">
            {cue.busy ? "Buscando la misma calidad en castellano…" : "En pausa. Al reanudar pasa al siguiente."}
          </p>
          <div className="mt-3 flex gap-2">
            <button
              type="button"
              onClick={() => void playNextEpisode()}
              className="rounded-full bg-white px-3 py-1.5 text-[12px] font-semibold text-black"
            >
              Reproducir ahora
            </button>
            <button
              type="button"
              onClick={cancelUpNext}
              className="rounded-full border border-white/15 px-3 py-1.5 text-[12px] text-white/70"
            >
              Cancelar
            </button>
          </div>
        </div>
      )}

      {/* ---------- Barra inferior ---------- */}
      <footer
        className={`absolute inset-x-0 bottom-0 z-20 bg-gradient-to-t from-black/90 via-black/45 to-transparent pt-16 ${chrome}`}
        onMouseMove={onWake}
      >
        <div className="px-8 pb-6">
          <SeekBar timePos={timePos} duration={duration} bufferPercent={bufferPercent} />

          <div className="mt-3 flex items-center gap-3">
            {/* Play / pausa */}
            <button
              type="button"
              onClick={() => void togglePause()}
              aria-label={paused ? "Reproducir" : "Pausar"}
              className="pointer-events-auto grid h-12 w-12 shrink-0 place-items-center rounded-full bg-gradient-to-br from-indigo-500 to-purple-600 text-white shadow-[0_8px_24px_rgba(99,102,241,0.45)] transition hover:brightness-110 active:scale-95"
            >
              {paused ? <PlayIcon className="ml-0.5 h-5 w-5" /> : <PauseIcon className="h-5 w-5" />}
            </button>

            <button
              type="button"
              onClick={() => void seekBy(-10)}
              aria-label="Retroceder 10 segundos"
              className="pointer-events-auto grid h-9 w-9 place-items-center rounded-full text-white/75 transition hover:bg-white/10 hover:text-white"
            >
              <Back10Icon className="h-5 w-5" />
            </button>
            <button
              type="button"
              onClick={() => void seekBy(10)}
              aria-label="Avanzar 10 segundos"
              className="pointer-events-auto grid h-9 w-9 place-items-center rounded-full text-white/75 transition hover:bg-white/10 hover:text-white"
            >
              <Forward10Icon className="h-5 w-5" />
            </button>

            <div className="pointer-events-auto ml-1">
              <VolumeControl />
            </div>

            <div className="ml-auto flex items-center gap-2">
              <div className="pointer-events-auto pr-2 font-mono text-xs tabular-nums text-white/85">
                {formatTime(timePos)}
                <span className="mx-1.5 text-white/30">/</span>
                <span className="text-white/45">
                  {formatRemaining(timePos, duration)} · {formatTime(duration)}
                </span>
              </div>

              <div className="pointer-events-auto relative">
                <button
                  type="button"
                  onClick={() => {
                    setTrackMenuOpen(false);
                    setStatsOpen(!statsOpen);
                  }}
                  aria-label="Estadísticas"
                  aria-expanded={statsOpen}
                  className={`grid h-9 w-9 place-items-center rounded-full border transition ${
                    statsOpen
                      ? "border-indigo-400/40 bg-indigo-500/20 text-indigo-200"
                      : "border-white/10 bg-white/5 text-white/75 hover:bg-white/10 hover:text-white"
                  }`}
                >
                  <StatsIcon className="h-[18px] w-[18px]" />
                </button>
                <StatsPanel />
              </div>

              <div className="pointer-events-auto relative">
                <button
                  type="button"
                  onClick={() => {
                    setStatsOpen(false);
                    setTrackMenuOpen(!trackMenuOpen);
                  }}
                  aria-label="Ajustes de pista"
                  aria-expanded={trackMenuOpen}
                  className={`grid h-9 w-9 place-items-center rounded-full border transition ${
                    trackMenuOpen
                      ? "border-indigo-400/40 bg-indigo-500/20 text-indigo-200"
                      : "border-white/10 bg-white/5 text-white/75 hover:bg-white/10 hover:text-white"
                  }`}
                >
                  <SubtitlesIcon className="h-[18px] w-[18px]" />
                </button>
                <TrackPanel />
              </div>

              <div className="pointer-events-auto">
                <QualityMenu />
              </div>

              <div className="pointer-events-auto">
                <SpeedMenu />
              </div>

              <button
                type="button"
                onClick={() => void toggleFullscreen()}
                aria-label={fullscreen ? "Salir de pantalla completa" : "Pantalla completa"}
                className="pointer-events-auto grid h-9 w-9 place-items-center rounded-full border border-white/10 bg-white/5 text-white/75 transition hover:bg-white/10 hover:text-white"
              >
                {fullscreen ? (
                  <ExitFullscreenIcon className="h-[18px] w-[18px]" />
                ) : (
                  <FullscreenIcon className="h-[18px] w-[18px]" />
                )}
              </button>
            </div>
          </div>
        </div>
      </footer>
    </>
  );
}

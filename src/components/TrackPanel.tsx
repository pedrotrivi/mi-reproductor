import { EQ_DISABLED_HINT, EQ_PRESETS, eqPresetLabel } from "../lib/audio";
import { rememberSeriesTrack } from "../lib/trackPrefs";
import { codecLabel, trackDetail, trackName } from "../lib/format";
import {
  changeSubDelay,
  flashStatus,
  selectTrack,
  usePlayerStore,
  type MediaTrack,
} from "../store/playerStore";
import { useSettingsStore } from "../store/settingsStore";
import { CheckIcon } from "./Icons";

function TrackRow({ track, onSelect }: { track: MediaTrack; onSelect: () => void }) {
  const detail = trackDetail(track);

  return (
    <button
      type="button"
      onClick={onSelect}
      aria-pressed={track.selected}
      className={`flex w-full items-center gap-2.5 rounded-xl border px-3 py-2 text-left transition ${
        track.selected
          ? "border-indigo-500/40 bg-indigo-500/20 text-white"
          : "border-transparent text-white/70 hover:border-white/10 hover:bg-white/5 hover:text-white"
      }`}
    >
      <span
        className={`h-1.5 w-1.5 shrink-0 rounded-full transition ${
          track.selected ? "bg-indigo-400 shadow-[0_0_6px_rgba(129,140,248,0.9)]" : "bg-white/20"
        }`}
      />
      <span className="min-w-0 flex-1">
        <span className="block truncate text-[13px] leading-tight">{trackName(track)}</span>
        {detail.length > 0 && (
          <span className="mt-0.5 block truncate font-mono text-[10px] uppercase tracking-wide text-white/35">
            {detail.join(" · ")}
          </span>
        )}
      </span>
      <span className="shrink-0 rounded-md bg-white/5 px-1.5 py-0.5 font-mono text-[9px] uppercase tracking-wide text-white/45">
        {codecLabel(track.codec)}
      </span>
      {track.selected && <CheckIcon className="h-3.5 w-3.5 shrink-0 text-indigo-300" />}
    </button>
  );
}

function Section({ title, count }: { title: string; count: number }) {
  return (
    <div className="mb-1.5 flex items-center justify-between px-1">
      <p className="text-[10px] font-semibold uppercase tracking-[0.14em] text-white/45">{title}</p>
      <span className="rounded-full bg-white/5 px-2 py-0.5 font-mono text-[10px] text-white/40">
        {count} {count === 1 ? "pista" : "pistas"}
      </span>
    </div>
  );
}

export function TrackPanel() {
  const open = usePlayerStore((state) => state.trackMenuOpen);
  const audioTracks = usePlayerStore((state) => state.audioTracks);
  const subtitleTracks = usePlayerStore((state) => state.subtitleTracks);
  const subDelay = usePlayerStore((state) => state.subDelay);
  const eqPreset = useSettingsStore((state) => state.settings.player.eqPreset);
  const speakerLayout = useSettingsStore((state) => state.settings.player.speakerLayout);
  const setEqPreset = useSettingsStore((state) => state.setEqPreset);

  if (!open) return null;

  const subsOff = subtitleTracks.length === 0 || subtitleTracks.every((track) => !track.selected);
  const eqDisabled = speakerLayout === "passthrough";

  return (
    <div
      role="dialog"
      aria-label="Ajustes de pista"
      className="pointer-events-auto absolute bottom-[calc(100%+0.75rem)] right-0 z-40 max-h-[70vh] w-[21rem] overflow-hidden rounded-2xl border border-white/10 bg-[#0d0d16]/85 shadow-[0_24px_60px_rgba(0,0,0,0.65)] backdrop-blur-xl"
    >
      <div className="flex items-center justify-between border-b border-white/5 px-4 py-3">
        <p className="text-[10px] font-semibold uppercase tracking-[0.16em] text-white/55">Ajustes de pista</p>
        <span className="rounded-full border border-indigo-400/20 bg-indigo-500/15 px-2 py-0.5 text-[9px] font-medium uppercase tracking-wide text-indigo-200">
          Auto-Detect
        </span>
      </div>

      <div className="max-h-[52vh] overflow-y-auto px-3 py-3">
        <Section title="Audio" count={audioTracks.length} />
        <div className="mb-4 flex flex-col gap-1">
          {audioTracks.length === 0 && (
            <p className="px-3 py-2 text-[13px] text-white/35">Sin pistas de audio.</p>
          )}
          {audioTracks.map((track) => (
            <TrackRow
              key={`a-${track.id}`}
              track={track}
              onSelect={() => {
                rememberSeriesTrack("audio", track);
                void selectTrack("audio", track.id);
              }}
            />
          ))}
        </div>

        <Section title="Subtítulos" count={subtitleTracks.length} />
        <div className="flex flex-col gap-1">
          <button
            type="button"
            onClick={() => {
              rememberSeriesTrack("sub", null);
              void selectTrack("sub", -1);
            }}
            aria-pressed={subsOff}
            className={`flex w-full items-center gap-2.5 rounded-xl border px-3 py-2 text-left text-[13px] transition ${
              subsOff
                ? "border-indigo-500/40 bg-indigo-500/20 text-white"
                : "border-transparent text-white/70 hover:border-white/10 hover:bg-white/5 hover:text-white"
            }`}
          >
            <span
              className={`h-1.5 w-1.5 shrink-0 rounded-full ${
                subsOff ? "bg-indigo-400 shadow-[0_0_6px_rgba(129,140,248,0.9)]" : "bg-white/20"
              }`}
            />
            <span className="flex-1">Desactivados (Off)</span>
            {subsOff && <CheckIcon className="h-3.5 w-3.5 text-indigo-300" />}
          </button>
          {subtitleTracks.map((track) => (
            <TrackRow
              key={`s-${track.id}`}
              track={track}
              onSelect={() => {
                rememberSeriesTrack("sub", track);
                void selectTrack("sub", track.id);
              }}
            />
          ))}
        </div>

        <div className="mt-4 border-t border-white/5 pt-3">
          <div className="mb-2 flex items-center justify-between px-1">
            <p className="text-[10px] font-semibold uppercase tracking-[0.14em] text-white/45">
              Ecualización
            </p>
            <span className="rounded-full bg-white/5 px-2 py-0.5 font-mono text-[10px] text-white/40">
              {eqPresetLabel(eqPreset)}
            </span>
          </div>
          <div role="radiogroup" className="grid grid-cols-4 gap-1">
            {EQ_PRESETS.map((preset) => {
              const active = preset.id === eqPreset;
              return (
                <button
                  key={preset.id}
                  type="button"
                  role="radio"
                  aria-checked={active}
                  disabled={eqDisabled}
                  title={preset.hint}
                  onClick={() =>
                    void setEqPreset(preset.id).then(() => {
                      if (useSettingsStore.getState().settings.player.eqPreset === preset.id) {
                        flashStatus(`Ecualización · ${preset.label}`, 2500);
                      }
                    })
                  }
                  className={`rounded-lg border px-1 py-1.5 text-[10.5px] font-medium transition disabled:cursor-default disabled:opacity-35 ${
                    active
                      ? "border-indigo-400/40 bg-indigo-500/20 text-white"
                      : "border-white/10 bg-white/[0.03] text-white/60 hover:border-white/20 hover:bg-white/[0.07] hover:text-white"
                  }`}
                >
                  {preset.label}
                </button>
              );
            })}
          </div>
          {eqDisabled && (
            <p className="mt-2 px-1 text-[10px] leading-snug text-amber-200/75">
              {EQ_DISABLED_HINT}
            </p>
          )}
        </div>
      </div>

      <div className="flex items-center justify-between gap-3 border-t border-white/5 bg-white/[0.02] px-4 py-2.5">
        <span className="text-[10px] font-semibold uppercase tracking-[0.14em] text-white/40">
          Sincronización
        </span>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            aria-label="Retrasar subtítulos"
            onClick={() => void changeSubDelay(subDelay - 0.1)}
            className="grid h-7 w-7 place-items-center rounded-lg border border-white/10 bg-white/5 text-sm text-white/80 transition hover:bg-white/10 hover:text-white"
          >
            −
          </button>
          <span className="w-14 text-center font-mono text-xs tabular-nums text-white/85">
            {subDelay >= 0 ? "+" : "−"}
            {Math.abs(subDelay).toFixed(1)} s
          </span>
          <button
            type="button"
            aria-label="Adelantar subtítulos"
            onClick={() => void changeSubDelay(subDelay + 0.1)}
            className="grid h-7 w-7 place-items-center rounded-lg border border-white/10 bg-white/5 text-sm text-white/80 transition hover:bg-white/10 hover:text-white"
          >
            +
          </button>
        </div>
      </div>
    </div>
  );
}

import { changeVolume, toggleMute, usePlayerStore } from "../store/playerStore";
import { MutedIcon, VolumeIcon } from "./Icons";

export function VolumeControl() {
  const volume = usePlayerStore((state) => state.volume);
  const muted = usePlayerStore((state) => state.muted);
  const level = muted ? 0 : Math.round((volume / 100) * 100);

  return (
    <div className="flex items-center gap-2">
      <button
        type="button"
        onClick={() => void toggleMute()}
        aria-label={muted ? "Activar sonido" : "Silenciar"}
        className="grid h-9 w-9 place-items-center rounded-full text-white/75 transition hover:bg-white/10 hover:text-white"
      >
        {muted || level === 0 ? <MutedIcon className="h-5 w-5" /> : <VolumeIcon className="h-5 w-5" />}
      </button>
      <div className="group/vol relative flex h-6 w-24 items-center">
        <div className="pointer-events-none absolute inset-x-0 top-1/2 h-1 -translate-y-1/2 overflow-hidden rounded-full bg-white/15 transition-all group-hover/vol:h-1.5">
          <div
            className="absolute inset-y-0 left-0 rounded-full bg-gradient-to-r from-indigo-400 to-purple-400"
            style={{ width: `${level}%` }}
          />
        </div>
        <span
          className="pointer-events-none absolute top-1/2 h-2.5 w-2.5 -translate-x-1/2 -translate-y-1/2 rounded-full bg-white opacity-0 shadow-[0_0_8px_rgba(129,140,248,0.8)] transition-opacity group-hover/vol:opacity-100"
          style={{ left: `${level}%` }}
        />
        <input
          aria-label="Volumen"
          type="range"
          min={0}
          max={150}
          step={1}
          value={Math.round(volume)}
          onChange={(event) => void changeVolume(Number(event.target.value))}
          className="absolute inset-0 h-full w-full cursor-pointer opacity-0"
        />
      </div>
      <span className="w-9 font-mono text-[11px] tabular-nums text-white/45">{Math.round(volume)}%</span>
    </div>
  );
}

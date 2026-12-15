import { useRef, useState } from "react";
import { formatTime } from "../lib/format";
import { seekTo } from "../store/playerStore";

interface SeekBarProps {
  timePos: number;
  duration: number;
  bufferPercent: number;
}

export function SeekBar({ timePos, duration, bufferPercent }: SeekBarProps) {
  const trackRef = useRef<HTMLDivElement | null>(null);
  const [hover, setHover] = useState<{ x: number; time: number } | null>(null);

  const max = duration > 0 ? duration : 0;
  const played = max > 0 ? Math.min(100, Math.max(0, (timePos / max) * 100)) : 0;
  const cached = max > 0 ? Math.min(100, Math.max(played, bufferPercent)) : 0;
  const progressGradient = "linear-gradient(90deg, #6366f1 0%, #818cf8 45%, #a855f7 100%)";

  const handleMove = (event: React.MouseEvent<HTMLDivElement>) => {
    if (max <= 0) return;
    const rect = trackRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0) return;
    const ratio = Math.min(1, Math.max(0, (event.clientX - rect.left) / rect.width));
    setHover({ x: ratio * rect.width, time: ratio * max });
  };

  return (
    <div
      ref={trackRef}
      className="group/seek relative flex h-6 items-center"
      onMouseMove={handleMove}
      onMouseLeave={() => setHover(null)}
    >
      {/* carril */}
      <div className="pointer-events-none absolute inset-x-0 top-1/2 h-1.5 -translate-y-1/2 overflow-hidden rounded-full bg-white/15 transition-all duration-200 group-hover/seek:h-2">
        <div
          className="absolute inset-y-0 left-0 rounded-full bg-white/25"
          style={{ width: `${cached}%` }}
        />
        <div
          className="absolute inset-y-0 left-0 rounded-full"
          style={{ width: `${played}%`, backgroundImage: progressGradient }}
        />
      </div>

      {/* punto indicador */}
      {max > 0 && (
        <span
          className="pointer-events-none absolute top-1/2 h-3.5 w-3.5 -translate-x-1/2 -translate-y-1/2 rounded-full bg-white shadow-[0_0_12px_rgba(129,140,248,0.9)] transition-transform duration-150 group-hover/seek:scale-125"
          style={{ left: `${played}%` }}
        />
      )}

      {/* tooltip flotante */}
      {hover && max > 0 && (
        <div
          className="pointer-events-none absolute bottom-8 -translate-x-1/2 rounded-lg border border-white/10 bg-[#0d0d16]/90 px-2 py-1 font-mono text-[11px] tabular-nums text-white shadow-xl backdrop-blur-xl"
          style={{ left: hover.x }}
        >
          {formatTime(hover.time)}
        </div>
      )}

      <input
        aria-label="Posición"
        type="range"
        min={0}
        max={max || 0}
        step={0.05}
        value={Math.min(timePos, max || 0)}
        disabled={max <= 0}
        onChange={(event) => void seekTo(Number(event.target.value))}
        className="absolute inset-0 h-full w-full cursor-pointer opacity-0 disabled:cursor-default"
      />
    </div>
  );
}

import { codecLabel, formatTime, qualityLabel } from "../lib/format";
import { usePlayerStore } from "../store/playerStore";

function Row({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-center justify-between gap-3 px-3 py-1.5">
      <span className="text-[10px] font-medium uppercase tracking-[0.12em] text-white/35">{label}</span>
      <span className="truncate font-mono text-[11px] tabular-nums text-white/85">{value}</span>
    </div>
  );
}

export function StatsPanel() {
  const open = usePlayerStore((state) => state.statsOpen);
  const stats = usePlayerStore((state) => state.stats);
  const bufferPercent = usePlayerStore((state) => state.bufferPercent);
  const videoHeight = usePlayerStore((state) => state.videoHeight);
  const videoGamma = usePlayerStore((state) => state.videoGamma);
  const audioCodec = usePlayerStore((state) => state.audioCodec);
  const speed = usePlayerStore((state) => state.speed);
  const subDelay = usePlayerStore((state) => state.subDelay);
  const duration = usePlayerStore((state) => state.duration);

  if (!open) return null;

  const quality = qualityLabel(videoHeight, videoGamma) ?? "—";

  return (
    <div
      role="dialog"
      aria-label="Estadísticas técnicas"
      className="pointer-events-auto absolute bottom-[calc(100%+0.75rem)] right-0 z-40 w-[17.5rem] overflow-hidden rounded-2xl border border-white/10 bg-[#0d0d16]/85 shadow-[0_24px_60px_rgba(0,0,0,0.65)] backdrop-blur-xl"
    >
      <div className="border-b border-white/5 px-4 py-3">
        <p className="text-[10px] font-semibold uppercase tracking-[0.16em] text-white/55">
          Estadísticas técnicas
        </p>
      </div>
      <div className="divide-y divide-white/[0.04] py-1">
        <Row label="Resolución" value={quality} />
        <Row label="Fotogramas" value={`${stats.fps.toFixed(2)} fps`} />
        <Row label="Descartados" value={String(stats.droppedFrames)} />
        <Row label="Caché" value={`${stats.cacheSeconds.toFixed(1)} s · ${bufferPercent.toFixed(0)}%`} />
        <Row label="Decodificación" value={stats.hwdec || "—"} />
        <Row label="Audio" value={codecLabel(audioCodec)} />
        <Row label="Velocidad" value={`${speed}x`} />
        <Row label="Sub-delay" value={`${subDelay >= 0 ? "+" : ""}${subDelay.toFixed(1)} s`} />
        <Row label="Duración" value={formatTime(duration)} />
      </div>
    </div>
  );
}

/**
 * Menú de calidad del OSD.
 *
 * Una fila por resolución disponible (`4K · 24.5 GB`). Al elegir una se guarda
 * el segundo actual, se resuelve el enlace en TorBox/AllDebrid y se salta al
 * mismo punto: es el mismo esqueleto visual que `SpeedMenu`.
 */

import { useState } from "react";
import {
  currentQualityBucket,
  QUALITY_BUCKET_LABEL,
  qualityKey,
  type QualityChoice,
} from "../lib/quality";
import { switchToAlternative } from "../lib/qualitySwitch";
import { useCatalogStore } from "../store/catalogStore";
import { usePlayerStore } from "../store/playerStore";
import { CheckIcon, ChevronDownIcon } from "./Icons";

export function QualityMenu() {
  const key = usePlayerStore((state) => state.alternativesKey);
  const alternatives = usePlayerStore((state) => state.alternatives);
  const open = usePlayerStore((state) => state.qualityMenuOpen);
  const setOpen = usePlayerStore((state) => state.setQualityMenuOpen);
  const playback = useCatalogStore((state) => state.playback);
  const videoHeight = usePlayerStore((state) => state.videoHeight);
  const busy = usePlayerStore((state) => state.busy);
  const [switching, setSwitching] = useState<string | null>(null);

  const episodeKey = playback
    ? qualityKey(playback.item.key, playback.source.season, playback.source.episode)
    : null;
  // Alternativas de otro título/episodio no se pintan: serían enlaces ajenos.
  const choices: QualityChoice[] = episodeKey !== null && key === episodeKey ? alternatives : [];
  if (choices.length === 0) return null;

  const current = currentQualityBucket(playback?.source.quality, videoHeight);
  const label = QUALITY_BUCKET_LABEL[current] ?? "Calidad";
  const disabled = switching !== null || busy;

  const choose = async (choice: QualityChoice) => {
    if (choice.bucket === current || disabled) return;
    setSwitching(choice.bucket);
    try {
      await switchToAlternative(choice);
    } finally {
      setSwitching(null);
    }
  };

  return (
    <div className="relative">
      <button
        type="button"
        onClick={() => setOpen(!open)}
        aria-haspopup="menu"
        aria-expanded={open}
        title="Cambiar la resolución sin perder el punto de reproducción"
        className="flex h-9 items-center gap-1.5 rounded-full border border-white/10 bg-white/5 px-3 text-xs font-medium text-white/85 backdrop-blur-xl transition hover:bg-white/10 hover:text-white"
      >
        <span className="h-1.5 w-1.5 rounded-full bg-indigo-400" />
        {label}
        <ChevronDownIcon className={`h-3.5 w-3.5 transition-transform ${open ? "rotate-180" : ""}`} />
      </button>

      {open && (
        <div
          role="menu"
          className="absolute bottom-[calc(100%+0.6rem)] left-1/2 w-44 -translate-x-1/2 overflow-hidden rounded-xl border border-white/10 bg-[#0d0d16]/90 p-1 shadow-2xl backdrop-blur-xl"
        >
          {choices.map((choice) => {
            const active = choice.bucket === current;
            const loading = switching === choice.bucket;
            return (
              <button
                key={choice.bucket}
                role="menuitemradio"
                aria-checked={active}
                type="button"
                disabled={disabled && !loading}
                title={choice.detail}
                onClick={() => void choose(choice)}
                className={`flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-xs transition ${
                  active
                    ? "bg-indigo-500/20 text-indigo-200"
                    : "text-white/75 hover:bg-white/10 hover:text-white disabled:opacity-50"
                }`}
              >
                <span className="flex min-w-0 items-center gap-1.5">
                  <span className="font-semibold">{choice.label}</span>
                  {choice.size && choice.size !== "—" && (
                    <span className="truncate text-[10.5px] text-white/40">{choice.size}</span>
                  )}
                </span>
                {loading ? (
                  <span className="h-3 w-3 animate-spin rounded-full border-2 border-white/30 border-t-white" />
                ) : active ? (
                  <CheckIcon className="h-3.5 w-3.5" />
                ) : null}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}

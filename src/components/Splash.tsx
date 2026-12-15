import { useEffect, useState } from "react";
import banner from "../assets/banner.jpg";
import logo from "../assets/logo.png";

/** Tiempo mínimo en pantalla: por debajo se ve como un parpadeo. */
const MIN_VISIBLE_MS = 1300;
/** Red de seguridad: si los ajustes no cargan, la bienvenida no se queda fija. */
const MAX_WAIT_MS = 4000;
/** Duración del fundido (coincide con `duration-500`). */
const FADE_MS = 520;

/**
 * Pantalla de bienvenida del arranque: banner de la app, logo y nombre.
 * Se desvanece en cuanto los ajustes están listos (con un mínimo para que no
 * parpadee) y se desmonta del todo al acabar el fundido.
 */
export function Splash({ ready }: { ready: boolean }) {
  const [minDone, setMinDone] = useState(false);
  const [timeout, setTimeoutDone] = useState(false);
  const [gone, setGone] = useState(false);

  useEffect(() => {
    const timer = window.setTimeout(() => setMinDone(true), MIN_VISIBLE_MS);
    return () => window.clearTimeout(timer);
  }, []);

  useEffect(() => {
    const timer = window.setTimeout(() => setTimeoutDone(true), MAX_WAIT_MS);
    return () => window.clearTimeout(timer);
  }, []);

  const fading = minDone && (ready || timeout);

  useEffect(() => {
    if (!fading) return;
    const timer = window.setTimeout(() => setGone(true), FADE_MS);
    return () => window.clearTimeout(timer);
  }, [fading]);

  if (gone) return null;

  return (
    <div
      aria-hidden="true"
      className={`pointer-events-none absolute inset-0 z-[60] overflow-hidden bg-[#09090f] transition-opacity duration-500 ${
        fading ? "opacity-0" : "opacity-100"
      }`}
    >
      <img
        src={banner}
        alt=""
        draggable={false}
        className="absolute inset-0 h-full w-full scale-105 object-cover opacity-70"
      />
      <div className="absolute inset-0 bg-gradient-to-t from-[#09090f] via-[#09090f]/75 to-[#09090f]/35" />

      <div className="relative flex h-full flex-col items-center justify-center gap-6">
        <div className="h-24 w-24 overflow-hidden rounded-3xl shadow-[0_24px_70px_rgba(0,0,0,0.75)] ring-1 ring-white/15">
          <img src={logo} alt="TRVideos" draggable={false} className="h-full w-full object-cover" />
        </div>

        <div className="text-center">
          <p className="text-[26px] font-bold tracking-[0.18em] text-white drop-shadow-[0_4px_24px_rgba(0,0,0,0.8)]">
            TRVideos
          </p>
          <p className="mt-2 text-[10px] font-medium uppercase tracking-[0.34em] text-indigo-300/80">
            4K · HDR · Atmos
          </p>
        </div>

        <div className="h-[3px] w-40 overflow-hidden rounded-full bg-white/10">
          <div className="h-full w-1/3 animate-[splash-bar_1.2s_ease-in-out_infinite] rounded-full bg-gradient-to-r from-indigo-500 to-purple-500" />
        </div>
      </div>
    </div>
  );
}

import { useWindowControls } from "../hooks/useWindowControls";
import { openSettings } from "../store/settingsStore";
import { SettingsIcon } from "./Icons";

/** Iconos finos de 10x10 al estilo de la barra de Windows 11. */
function Minimize() {
  return (
    <svg viewBox="0 0 10 10" className="h-2.5 w-2.5" aria-hidden="true">
      <path d="M0 5h10" stroke="currentColor" strokeWidth="1" />
    </svg>
  );
}

function Maximize() {
  return (
    <svg viewBox="0 0 10 10" className="h-2.5 w-2.5" aria-hidden="true">
      <rect x="0.5" y="0.5" width="9" height="9" fill="none" stroke="currentColor" strokeWidth="1" />
    </svg>
  );
}

function Restore() {
  return (
    <svg viewBox="0 0 10 10" className="h-2.5 w-2.5" aria-hidden="true">
      <rect x="0.5" y="2.5" width="7" height="7" fill="none" stroke="currentColor" strokeWidth="1" />
      <path d="M2.5 2.5V0.5h7v7h-2" fill="none" stroke="currentColor" strokeWidth="1" />
    </svg>
  );
}

function Close() {
  return (
    <svg viewBox="0 0 10 10" className="h-2.5 w-2.5" aria-hidden="true">
      <path d="M0 0l10 10M10 0L0 10" stroke="currentColor" strokeWidth="1" />
    </svg>
  );
}

/** Minimizar / Maximizar-Restaurar / Cerrar. Se usa en la home y en el reproductor. */
export function WindowControls({ className = "" }: { className?: string }) {
  const { maximized, minimize, toggleMaximize, close } = useWindowControls();

  return (
    <div className={`pointer-events-auto flex items-stretch ${className}`}>
      <button
        type="button"
        onClick={minimize}
        aria-label="Minimizar"
        title="Minimizar"
        className="grid w-10 place-items-center text-white/55 transition hover:bg-white/10 hover:text-white"
      >
        <Minimize />
      </button>
      <button
        type="button"
        onClick={toggleMaximize}
        aria-label={maximized ? "Restaurar" : "Maximizar"}
        title={maximized ? "Restaurar" : "Maximizar"}
        className="grid w-10 place-items-center text-white/55 transition hover:bg-white/10 hover:text-white"
      >
        {maximized ? <Restore /> : <Maximize />}
      </button>
      <button
        type="button"
        onClick={close}
        aria-label="Cerrar"
        title="Cerrar"
        className="grid w-10 place-items-center text-white/55 transition hover:bg-red-600 hover:text-white"
      >
        <Close />
      </button>
    </div>
  );
}

/**
 * Barra de título del reproductor (32px). Con `decorations: false` esta barra
 * sustituye a la nativa y evita el conflicto entre transparencia y marco.
 */
export function TitleBar({ hidden }: { hidden: boolean }) {
  return (
    <div
      className={`absolute inset-x-0 top-0 z-30 flex h-8 items-stretch transition-opacity duration-300 ${
        hidden ? "pointer-events-none opacity-0" : "opacity-100"
      }`}
    >
      {/* Zona de arrastre: en Windows el doble clic nativo maximiza/restaura. */}
      <div data-tauri-drag-region className="pointer-events-auto flex-1" />
      <button
        type="button"
        onClick={() => openSettings()}
        aria-label="Ajustes"
        title="Ajustes (Ctrl+,)"
        className="pointer-events-auto grid w-9 place-items-center text-white/50 transition hover:bg-white/10 hover:text-white"
      >
        <SettingsIcon className="h-3.5 w-3.5" />
      </button>
      <WindowControls className="h-8" />
    </div>
  );
}

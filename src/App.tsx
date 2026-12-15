import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";
import { HomeView } from "./components/HomeView";
import { Onboarding } from "./components/Onboarding";
import { DebridCloudPanel } from "./components/DebridCloudPanel";
import { PlayerOSD } from "./components/PlayerOSD";
import { SettingsPanel } from "./components/settings/SettingsPanel";
import { SourceDialog } from "./components/SourceDialog";
import { Splash } from "./components/Splash";
import { TitleBar } from "./components/TitleBar";
import { usePlaybackSession } from "./hooks/usePlaybackSession";
import { useFullscreen } from "./hooks/useFullscreen";
import { useIdleHide } from "./hooks/useIdleHide";
import { usePlayerHotkeys } from "./hooks/usePlayerHotkeys";
import { registerNetworkPrefs } from "./lib/dataSaver";
import { useCatalogStore } from "./store/catalogStore";
import { useSettingsStore } from "./store/settingsStore";
import {
  tauriAvailable,
  usePlayerStore,
  type MediaTrack,
  type PlayerTick,
} from "./store/playerStore";


export default function App() {
  usePlaybackSession();
  const activeView = useCatalogStore((state) => state.activeView);
  const hydrate = useCatalogStore((state) => state.hydrate);

  const error = usePlayerStore((state) => state.error);
  const setError = usePlayerStore((state) => state.setError);
  const setStatus = usePlayerStore((state) => state.setStatus);
  const applyTick = usePlayerStore((state) => state.applyTick);
  const applyTracks = usePlayerStore((state) => state.applyTracks);
  const inputOpen = usePlayerStore((state) => state.inputOpen);
  const trackMenuOpen = usePlayerStore((state) => state.trackMenuOpen);
  const statsOpen = usePlayerStore((state) => state.statsOpen);
  const speedMenuOpen = usePlayerStore((state) => state.speedMenuOpen);
  const qualityMenuOpen = usePlayerStore((state) => state.qualityMenuOpen);
  const paused = usePlayerStore((state) => state.paused);
  const duration = usePlayerStore((state) => state.duration);

  const playerView = activeView === "player";
  const [fullscreen, setFullscreen] = useState(false);
  const toggleFullscreenRaw = useFullscreen();
  const toggleFullscreen = useCallback(() => {
    void toggleFullscreenRaw().then(setFullscreen);
  }, [toggleFullscreenRaw]);

  // Auto-ocultado: solo en el reproductor, reproduciendo y sin paneles abiertos.
  const playing = !paused && duration > 0;
  const panelsOpen = trackMenuOpen || statsOpen || speedMenuOpen || qualityMenuOpen || inputOpen;
  const { idle, wake } = useIdleHide(playerView && playing && !panelsOpen);

  usePlayerHotkeys(toggleFullscreen, fullscreen, playerView);

  // Catálogo + continuar viendo desde localStorage. Esperamos a que los ajustes
  // estén cargados para que la Home sepa si TMDB está conectado.
  const settingsLoaded = useSettingsStore((state) => state.loaded);
  useEffect(() => {
    if (settingsLoaded) hydrate();
  }, [settingsLoaded, hydrate]);

  // Ajustes, secretos del Credential Manager y migración desde localStorage.
  const loadSettings = useSettingsStore((state) => state.load);
  useEffect(() => {
    void loadSettings();
  }, [loadSettings]);

  // Modo Ahorro de Datos: el store de ajustes alimenta el puente con mpv sin
  // crear un ciclo de imports entre stores (ver `lib/dataSaver`).
  useEffect(() => {
    registerNetworkPrefs(() => useSettingsStore.getState().settings.player);
  }, []);

  // Ctrl+, abre y cierra Ajustes (igual que en la mayoría de apps de escritorio).
  const settingsOpen = useSettingsStore((state) => state.open);
  const setSettingsOpen = useSettingsStore((state) => state.setOpen);
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key === ",") {
        event.preventDefault();
        setSettingsOpen(!settingsOpen);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [settingsOpen, setSettingsOpen]);

  // Eventos de libmpv (siempre escuchando: los ticks también alimentan “continuar viendo”).
  useEffect(() => {
    if (!tauriAvailable()) return;

    const unlisten: Promise<UnlistenFn>[] = [
      listen<PlayerTick>("player://tick", (event) => applyTick(event.payload)),
      listen<MediaTrack[]>("player://tracks", (event) => applyTracks(event.payload)),
      listen<string>("player://error", (event) => setError(event.payload)),
      listen<string>("player://status", (event) => setStatus(event.payload)),
    ];

    return () => {
      void Promise.all(unlisten).then((stops) => stops.forEach((stop) => stop()));
    };
  }, [applyTick, applyTracks, setError, setStatus]);

  // Al volver al catálogo, salimos de pantalla completa.
  useEffect(() => {
    if (playerView || !fullscreen) return;
    void toggleFullscreenRaw().then(setFullscreen);
  }, [playerView, fullscreen, toggleFullscreenRaw]);

  return (
    <main
      className={`relative h-screen w-screen overflow-hidden ${
        playerView ? "bg-transparent" : "bg-[#09090f]"
      } ${idle ? "cursor-none" : "cursor-default"}`}
    >

      {playerView ? (
        <>
          {/* Capa de vídeo: doble clic = pantalla completa, clic = mostrar UI */}
          <div
            className="absolute inset-0 z-0"
            onClick={wake}
            onDoubleClick={toggleFullscreen}
            onMouseMove={wake}
          />

          <TitleBar hidden={idle || fullscreen} />

          <PlayerOSD
            hidden={idle}
            onWake={wake}
            fullscreen={fullscreen}
            onToggleFullscreen={toggleFullscreen}
          />

          {/* Solo errores: durante la reproducción no se anuncia la fuente. */}
          {!inputOpen && error && (
            <div className="pointer-events-none absolute left-1/2 top-24 z-30 w-[min(34rem,calc(100vw-4rem))] -translate-x-1/2">
              <p
                className="truncate rounded-full border border-red-400/20 bg-red-950/70 px-4 py-2 text-center text-xs text-red-100 backdrop-blur-xl"
                title={error}
              >
                {error}
              </p>
            </div>
          )}
        </>
      ) : (
        <HomeView />
      )}

      <SourceDialog />
      <SettingsPanel />
      <DebridCloudPanel />
      <Onboarding />
      <Splash ready={settingsLoaded} />
    </main>
  );
}

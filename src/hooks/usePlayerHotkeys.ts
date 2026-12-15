import { useEffect } from "react";
import {
  nudgeVolume,
  seekBy,
  togglePause,
  toggleMute,
  usePlayerStore,
} from "../store/playerStore";

/**
 * Atajos globales. Se ignoran si el foco está en un campo de texto o si no
 * estamos en el reproductor.
 */
export function usePlayerHotkeys(toggleFullscreen: () => void, fullscreen: boolean, enabled = true) {
  useEffect(() => {
    if (!enabled) return;

    const onKey = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.isContentEditable)) {
        return;
      }

      const store = usePlayerStore.getState();
      switch (event.code) {
        case "Space":
          event.preventDefault();
          void togglePause();
          break;
        case "ArrowRight":
          event.preventDefault();
          void seekBy(10);
          break;
        case "ArrowLeft":
          event.preventDefault();
          void seekBy(-10);
          break;
        case "ArrowUp":
          event.preventDefault();
          void nudgeVolume(5);
          break;
        case "ArrowDown":
          event.preventDefault();
          void nudgeVolume(-5);
          break;
        case "KeyM":
          event.preventDefault();
          void toggleMute();
          break;
        case "KeyF":
          event.preventDefault();
          toggleFullscreen();
          break;
        case "Escape":
          if (store.trackMenuOpen || store.statsOpen || store.speedMenuOpen || store.inputOpen) {
            store.closePanels();
            store.setInputOpen(false);
          } else if (fullscreen) {
            toggleFullscreen();
          }
          break;
        default:
          break;
      }
    };

    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [toggleFullscreen, fullscreen, enabled]);
}

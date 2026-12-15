import { getCurrentWindow } from "@tauri-apps/api/window";
import { useCallback } from "react";
import { tauriAvailable } from "../store/playerStore";

export function useFullscreen() {
  return useCallback(async (): Promise<boolean> => {
    if (!tauriAvailable()) return false;
    try {
      const win = getCurrentWindow();
      const next = !(await win.isFullscreen());
      await win.setFullscreen(next);
      return next;
    } catch {
      return false;
    }
  }, []);
}

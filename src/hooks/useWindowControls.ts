import { getCurrentWindow } from "@tauri-apps/api/window";
import { useCallback, useEffect, useState } from "react";
import { tauriAvailable } from "../store/playerStore";

export function useWindowControls() {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!tauriAvailable()) return;
    const win = getCurrentWindow();
    let unlisten: (() => void) | undefined;

    const sync = () => {
      void win.isMaximized().then(setMaximized).catch(() => undefined);
    };
    sync();

    void win
      .onResized(() => sync())
      .then((stop) => {
        unlisten = stop;
      })
      .catch(() => undefined);

    return () => unlisten?.();
  }, []);

  const minimize = useCallback(() => {
    if (!tauriAvailable()) return;
    void getCurrentWindow().minimize().catch(() => undefined);
  }, []);

  const toggleMaximize = useCallback(() => {
    if (!tauriAvailable()) return;
    void getCurrentWindow()
      .toggleMaximize()
      .then(() => setMaximized((value) => !value))
      .catch(() => undefined);
  }, []);

  const close = useCallback(() => {
    if (!tauriAvailable()) return;
    void getCurrentWindow().close().catch(() => undefined);
  }, []);

  return { minimized: false, maximized, minimize, toggleMaximize, close };
}

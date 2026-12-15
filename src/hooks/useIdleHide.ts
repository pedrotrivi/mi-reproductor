import { useCallback, useEffect, useRef, useState } from "react";

/**
 * Oculta la UI tras `delay` ms sin actividad del ratón.
 * Si `enabled` es false (pausa, popover abierto, diálogo…) la UI queda siempre visible.
 */
export function useIdleHide(enabled: boolean, delay = 3000) {
  const [idle, setIdle] = useState(false);
  const timer = useRef<number | undefined>(undefined);

  const wake = useCallback(() => {
    setIdle(false);
    window.clearTimeout(timer.current);
    if (!enabled) return;
    timer.current = window.setTimeout(() => setIdle(true), delay);
  }, [enabled, delay]);

  useEffect(() => {
    wake();
  }, [wake]);

  useEffect(() => {
    const events: Array<keyof WindowEventMap> = ["mousemove", "mousedown", "wheel", "touchstart"];
    const handler = () => wake();
    events.forEach((name) => window.addEventListener(name, handler, { passive: true }));
    return () => {
      events.forEach((name) => window.removeEventListener(name, handler));
      window.clearTimeout(timer.current);
    };
  }, [wake]);

  return { idle: enabled && idle, wake, setIdle };
}

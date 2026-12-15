/** ¿Estamos dentro del webview de Tauri o en un navegador de desarrollo? */
export function tauriAvailable(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** Convierte el error de un `invoke` en un texto presentable. */
export function errorMessage(error: unknown, fallback = "la operación falló"): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return fallback;
}

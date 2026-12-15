import { invoke } from "@tauri-apps/api/core";

/**
 * Biblioteca del usuario en disco (`app_config_dir/library/<clave>.json`).
 *
 * `localStorage` depende del origen del webview, así que lo guardado en
 * `npm run tauri dev` (`http://localhost:1420`) no existe en la app compilada
 * (`http://tauri.localhost`). Estas listas se guardan en Rust para que dev y el
 * portable vean las mismas importaciones, el mismo "seguir viendo" y la misma
 * lista. `localStorage` se queda como caché para pintar al instante.
 */
export type LibraryKey = "imports" | "continue" | "watchlist" | "track-prefs";

const available = () =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in (window as unknown as Record<string, unknown>);

/** Lista guardada, o `null` si aún no hay fichero (primera ejecución). */
export async function loadLibrary<T>(key: LibraryKey): Promise<T[] | null> {
  if (!available()) return null;
  try {
    const raw = await invoke<string | null>("library_load", { key });
    if (!raw) return null;
    const parsed = JSON.parse(raw) as unknown;
    return Array.isArray(parsed) ? (parsed as T[]) : null;
  } catch {
    // Sin backend o JSON roto: se sigue con la copia de localStorage.
    return null;
  }
}

/**
 * Copia la lista al fichero. No se espera: la interfaz ya está actualizada y,
 * si el guardado falla, `localStorage` conserva la copia.
 *
 * Las claves de `DEBOUNCED` se escriben agrupadas porque cambian muy a menudo
 * (el progreso de reproducción se guarda cada segundo).
 */
const DEBOUNCED: LibraryKey[] = ["continue"];
const timers = new Map<LibraryKey, number>();

export function saveLibrary<T>(key: LibraryKey, value: T[]): void {
  if (!available()) return;
  const write = () =>
    void invoke("library_save", { key, json: JSON.stringify(value) }).catch(() => {
      /* disco lleno o sin permisos: la copia de localStorage sigue ahí */
    });

  if (!DEBOUNCED.includes(key)) {
    write();
    return;
  }
  const pending = timers.get(key);
  if (pending !== undefined) window.clearTimeout(pending);
  timers.set(
    key,
    window.setTimeout(() => {
      timers.delete(key);
      write();
    }, 1000),
  );
}

/**
 * Puente del Modo Ahorro de Datos con el reproductor.
 *
 * El webview decide (tiene los ajustes y ve la red) y el backend solo obedece:
 * `player_set_data_saver` recorta el `demuxer-*` de mpv para que no descargue
 * gigas por adelantado cuando se comparte conexión. Se aplica en cada carga,
 * así que cambiar el ajuste surte efecto en el siguiente vídeo sin reiniciar.
 */

import { invoke } from "@tauri-apps/api/core";
import { dataSaverActive, type PlayerNetworkPrefs } from "./quality";
import { tauriAvailable } from "./tauri";

/** Última decisión, para que la UI pueda pintarla sin volver a calcularla. */
let lastApplied = false;

/**
 * El store de ajustes se registra aquí al arrancar.
 *
 * Así este módulo no importa `settingsStore` (que a su vez importa el catálogo,
 * que importa el reproductor): sin ciclos entre stores.
 */
let prefsGetter: (() => PlayerNetworkPrefs) | null = null;

export function registerNetworkPrefs(getter: () => PlayerNetworkPrefs): void {
  prefsGetter = getter;
}

export function currentPrefs(): PlayerNetworkPrefs {
  return prefsGetter?.() ?? { maxPlaybackQuality: "auto" };
}

/** ¿El último valor aplicado al reproductor era el modo ahorro? */
export function dataSaverApplied(): boolean {
  return lastApplied;
}

/**
 * Calcula el modo ahorro con los ajustes actuales y lo aplica al backend.
 * Devuelve `true` si hay que recortar el búfer.
 */
export async function syncDataSaver(): Promise<boolean> {
  const enabled = dataSaverActive(currentPrefs());
  lastApplied = enabled;
  if (!tauriAvailable()) return enabled;
  try {
    await invoke("player_set_data_saver", { enabled });
  } catch {
    /* sin mpv (dev web) el ajuste solo afecta a la UI */
  }
  return enabled;
}

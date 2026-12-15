/**
 * Sondeo del audio real de una fuente.
 *
 * El release puede decir «Castellano» y traer latino (o solo VO). Antes de
 * dar una fuente por buena se leen sus pistas con `probe_stream_audio`, que
 * pide solo cabeceras al CDN y responde con el estado del doblaje. En Rust se
 * usa `ffprobe` si está instalado y, si no, el `libmpv` que ya lleva la app.
 */

import { invoke } from "@tauri-apps/api/core";
import { tauriAvailable } from "../lib/tauri";

/** `confirmed_es` = castellano claro · `ambiguous_es` = español sin región. */
export type EsAudioStatus = "confirmed_es" | "ambiguous_es" | "no_es";

export interface ProbedAudioTrack {
  index: number;
  /** `ac3`, `eac3`, `dts`, `aac`, `truehd`… */
  codecName: string;
  /** Canales reales: 2, 6, 8… (0 si el contenedor no lo declara). */
  channels: number;
  /** Etiqueta ISO-639: `spa`, `es`, `eng`… */
  language: string;
  /** Título de la pista («Castellano 5.1», «Español Latino»). */
  title: string;
  hasCastellano: boolean;
}

export interface StreamAudioProbe {
  status: EsAudioStatus;
  tracks: ProbedAudioTrack[];
}

export async function probeStreamAudio(url: string): Promise<StreamAudioProbe> {
  if (!tauriAvailable()) {
    throw new Error("Comprobar el audio solo está disponible dentro de la app");
  }
  return invoke<StreamAudioProbe>("probe_stream_audio", { url });
}

/** `5.1`, `2.0`, `7.1`… a partir del número de canales. */
export function channelsLabel(channels: number): string {
  switch (channels) {
    case 1:
      return "Mono";
    case 2:
      return "2.0";
    case 6:
      return "5.1";
    case 8:
      return "7.1";
    default:
      return channels > 0 ? `${channels} can.` : "";
  }
}

/** Etiqueta del estado para los avisos y el diálogo. */
export function esStatusLabel(status: EsAudioStatus): string {
  switch (status) {
    case "confirmed_es":
      return "Castellano confirmado";
    case "ambiguous_es":
      return "Español sin región";
    default:
      return "Sin castellano";
  }
}

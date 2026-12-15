/** Vocabulario de audio compartido por Ajustes y el reproductor. */

export type SpeakerLayout = "auto" | "stereo" | "5.1" | "7.1" | "passthrough";
export type EqPreset = "standard" | "cinema" | "voice" | "music";
export type AudioExclusive = "auto" | "always" | "never";

/** Dispositivo de salida tal y como lo reporta mpv (`audio-device-list`). */
export interface AudioDevice {
  /** Valor que se pasa a `audio-device`. */
  name: string;
  /** Nombre legible para el usuario. */
  description: string;
}

export interface AudioOption<T extends string> {
  id: T;
  label: string;
  hint: string;
}

/** Debe coincidir con `SPEAKER_LAYOUTS` de `settings.rs`. */
export const SPEAKER_LAYOUTS: AudioOption<SpeakerLayout>[] = [
  {
    id: "auto",
    label: "Automático",
    hint: "mpv negocia los canales con el receptor (auto-safe).",
  },
  {
    id: "stereo",
    label: "Estéreo",
    hint: "Todo se mezcla a 2.0: altavoces del PC o auriculares.",
  },
  {
    id: "5.1",
    label: "5.1",
    hint: "Fuerza 5.1 para receptores con central y surround.",
  },
  {
    id: "7.1",
    label: "7.1",
    hint: "Fuerza 7.1 con los altavoces laterales extra.",
  },
  {
    id: "passthrough",
    label: "Passthrough",
    hint: "Bitstream al AVR (AC3, DTS-HD, TrueHD). Sin EQ.",
  },
];

/** Debe coincidir con `EQ_PRESETS` de `settings.rs`. */
export const EQ_PRESETS: AudioOption<EqPreset>[] = [
  { id: "standard", label: "Estándar", hint: "Sin filtros: el audio tal y como viene." },
  { id: "cinema", label: "Cine", hint: "Refuerza graves y agudos para bandas sonoras." },
  { id: "voice", label: "Voces", hint: "Claridad en diálogos con compresión suave." },
  { id: "music", label: "Música", hint: "Curva en V suave para conciertos y videoclips." },
];

/** Debe coincidir con `AUDIO_EXCLUSIVE_MODES` de `settings.rs`. */
export const AUDIO_EXCLUSIVE_MODES: AudioOption<AudioExclusive>[] = [
  {
    id: "auto",
    label: "Automático",
    hint: "Exclusivo solo en passthrough: lo recomendado.",
  },
  {
    id: "always",
    label: "Siempre",
    hint: "También en PCM: menor latencia, pero la salida queda ocupada mientras reproduce.",
  },
  {
    id: "never",
    label: "Nunca",
    hint: "Modo compartido: máxima compatibilidad, sin bitstream.",
  },
];

export const EQ_DISABLED_HINT = "No disponible en modo Passthrough";

export function eqPresetLabel(preset: EqPreset): string {
  return EQ_PRESETS.find((option) => option.id === preset)?.label ?? "Estándar";
}

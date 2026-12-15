import { invoke } from "@tauri-apps/api/core";
import { create } from "zustand";
import type { AudioExclusive, EqPreset, SpeakerLayout } from "../lib/audio";
import type { PlaybackQualityCap } from "../lib/quality";
import { errorMessage, tauriAvailable } from "../lib/tauri";
import { clearTmdbCache, setTmdbConfigured } from "../services/tmdb";
import { useCatalogStore } from "./catalogStore";

export type DebridProviderId = "alldebrid" | "realdebrid" | "torbox";
export type SecretId = DebridProviderId | "tmdb" | "newznab" | "trakt";
export type SettingsSection = "services" | "playback" | "catalog" | "data" | "about";

export interface ServiceToggle {
  enabled: boolean;
}

export interface CatalogProfile {
  id: string;
  url: string;
  label: string;
  enabled: boolean;
}

export interface ExtraAddon {
  name: string;
  url: string;
  enabled: boolean;
}

export interface PlayerPrefs {
  /** Salida de audio: `auto`, `stereo`, `5.1`, `7.1` o `passthrough`. */
  speakerLayout: SpeakerLayout;
  /** Ecualización por defecto mientras no haya bitstream. */
  eqPreset: EqPreset;
  /** Exclusividad WASAPI: `auto`, `always` o `never`. */
  audioExclusive: AudioExclusive;
  hardwareDecoding: boolean;
  cacheMib: number;
  audioLang: string;
  subLang: string;
  /** Dispositivo de salida (`""` = el de Windows). */
  audioDevice: string;
  /** Reproducir lanza sola la mejor fuente en castellano que ya esté en caché. */
  autoplayBestEs: boolean;
  /**
   * Techo de resolución al reproducir: `auto` (sin límite), `1080p` o `720p`.
   * Por encima del techo no se elige ninguna fuente (Modo Ahorro de Datos).
   */
  maxPlaybackQuality: PlaybackQualityCap;
}

export interface Settings {
  version: number;
  firstRun: boolean;
  services: {
    alldebrid: ServiceToggle;
    realdebrid: ServiceToggle;
    torbox: ServiceToggle;
    /** Qué servicio resuelve los magnets cuando hay varios conectados. */
    debrid: { active: DebridProviderId };
    tmdb: ServiceToggle;
    /** Base de MediaFusion, sin `/stream/…`. Vacía = la instancia pública. */
    mediafusionUrl: string;
    /** Base de AIOStreams, sin `/stream/…`. Vacía = no se consulta. */
    aiostreamsUrl: string;
    /** Base de Zilean, sin `/dmm/filtered`. Vacía = no se consulta. */
    zileanUrl: string;
    /** Base Newznab (`https://…/api`). La API key es el secreto `newznab`. */
    newznabUrl: string;
    /** Client id público. El token es el secreto `trakt`. */
    trakt: { enabled: boolean; clientId: string };
    /** Addons Stremio extra. `url` es la base, con o sin `/manifest.json`. */
    extraStremioAddons: ExtraAddon[];
  };
  player: PlayerPrefs;
  catalogs: CatalogProfile[];
  nebula: {
    enabled: boolean;
    syncJsonPath: string;
    resolverUrl: string;
  };
}

export interface SecretStatus {
  id: SecretId;
  configured: boolean;
  /** `keyring` = guardado en este PC, `env` = solo desarrollo. */
  source: "keyring" | "env" | null;
  masked: string | null;
}

export interface TestResult {
  ok: boolean;
  account?: string;
  email?: string;
  plan?: string;
  premium?: boolean;
  /** ISO-8601 UTC. */
  expires?: string | null;
  detail?: string;
}

export interface DebridProviderMeta {
  id: DebridProviderId;
  name: string;
  blurb: string;
  placeholder: string;
  /** Dónde consigue el usuario la clave. */
  keySite: string;
  hint: string;
}

export const DEBRID_PROVIDERS: DebridProviderMeta[] = [
  {
    id: "alldebrid",
    name: "AllDebrid",
    blurb: "API v4.1 · magnets con caché y desbloqueo instantáneo.",
    placeholder: "API key de AllDebrid",
    keySite: "alldebrid.com/apikeys",
    hint: "Cadena de 16-24 caracteres. Solo se usa para desbloquear magnets.",
  },
  {
    id: "realdebrid",
    name: "Real-Debrid",
    blurb: "REST 1.0 · el clásico, con selección de archivos automática.",
    placeholder: "Token privado de Real-Debrid",
    keySite: "real-debrid.com/apitoken",
    hint: "Token privado (no la contraseña). Requiere cuenta Premium para torrents.",
  },
  {
    id: "torbox",
    name: "TorBox",
    blurb: "API v1 · enlaces CDN con planes Essential, Standard y Pro.",
    placeholder: "API key de TorBox",
    keySite: "torbox.app/settings",
    hint: "Sección «API» de tu cuenta. Los enlaces caducan a las 3 h, la app los renueva.",
  },
];

export const TMDB_SECRET: SecretId = "tmdb";
export const NEWZNAB_SECRET: SecretId = "newznab";
export const TRAKT_SECRET: SecretId = "trakt";
export const SECRET_IDS: SecretId[] = [...DEBRID_PROVIDERS.map((p) => p.id), TMDB_SECRET, NEWZNAB_SECRET, TRAKT_SECRET];

const LEGACY_ALDEBRID_KEY = "mi-reproductor.alldebrid.key";
const DEFAULT_LANGS = "es-ES,spa,es,castellano,spanish";

const toggle = (enabled = true): ServiceToggle => ({ enabled });

export const defaultSettings: Settings = {
  version: 4,
  firstRun: true,
  services: {
    alldebrid: toggle(),
    realdebrid: toggle(),
    torbox: toggle(),
    debrid: { active: "alldebrid" },
    tmdb: toggle(),
    mediafusionUrl: "",
    aiostreamsUrl: "",
    zileanUrl: "",
    newznabUrl: "",
    trakt: { enabled: false, clientId: "" },
    extraStremioAddons: [],
  },
  player: {
    speakerLayout: "auto",
    eqPreset: "standard",
    audioExclusive: "auto",
    hardwareDecoding: true,
    cacheMib: 512,
    audioLang: DEFAULT_LANGS,
    subLang: DEFAULT_LANGS,
    audioDevice: "",
    autoplayBestEs: false,
    maxPlaybackQuality: "auto",
  },
  catalogs: [],
  nebula: {
    enabled: false,
    syncJsonPath: "",
    resolverUrl: "",
  },
};

const mergeSettings = (current: Settings, partial: Partial<Settings>): Settings => {
  const base = { ...current, ...partial };
  if (partial.services) {
    base.services = { ...current.services, ...partial.services };
  }
  if (partial.player) {
    base.player = { ...current.player, ...partial.player };
  }
  const nebulaCurrent = current.nebula ?? defaultSettings.nebula;
  if (partial.nebula) {
    base.nebula = { ...nebulaCurrent, ...partial.nebula };
  } else if (!base.nebula) {
    base.nebula = nebulaCurrent;
  }
  return base;
};

const emptySecret = (id: SecretId): SecretStatus => ({
  id,
  configured: false,
  source: null,
  masked: null,
});

const emptySecrets = (): Record<SecretId, SecretStatus> => ({
  alldebrid: emptySecret("alldebrid"),
  realdebrid: emptySecret("realdebrid"),
  torbox: emptySecret("torbox"),
  tmdb: emptySecret("tmdb"),
  newznab: emptySecret("newznab"),
  trakt: emptySecret("trakt"),
});

export interface SettingsState {
  settings: Settings;
  loaded: boolean;
  open: boolean;
  section: SettingsSection;
  secrets: Record<SecretId, SecretStatus>;
  /** `null` = sin probar; `"testing"` = en curso; texto = error. */
  tests: Partial<Record<SecretId, TestResult | "testing" | string>>;
  busy: SecretId | null;
  settingsPath: string | null;
  error: string | null;
  notice: string | null;

  load: () => Promise<void>;
  patch: (partial: Partial<Settings>) => Promise<void>;
  save: (next: Settings) => Promise<void>;
  refreshSecret: (id: SecretId) => Promise<void>;
  saveSecret: (id: SecretId, value: string) => Promise<boolean>;
  clearSecret: (id: SecretId) => Promise<void>;
  testService: (id: SecretId) => Promise<void>;
  setOpen: (open: boolean, section?: SettingsSection) => void;
  setSection: (section: SettingsSection) => void;
  setActiveProvider: (id: DebridProviderId) => Promise<void>;
  /** Cambia la salida de audio en caliente (mpv + settings.json). */
  setSpeakerLayout: (layout: SpeakerLayout) => Promise<void>;
  /** Cambia la ecualización en caliente (mpv + settings.json). */
  setEqPreset: (preset: EqPreset) => Promise<void>;
  /** Cambia el dispositivo de salida en caliente (mpv + settings.json). */
  setAudioDevice: (device: string) => Promise<void>;
  /** Cambia la exclusividad WASAPI en caliente (mpv + settings.json). */
  setAudioExclusive: (mode: AudioExclusive) => Promise<void>;
  finishOnboarding: () => Promise<void>;
  restartOnboarding: () => Promise<void>;
  resetAll: () => Promise<void>;
  setError: (error: string | null) => void;
  setNotice: (notice: string | null) => void;
}

async function readSecrets(): Promise<Record<SecretId, SecretStatus>> {
  const secrets = emptySecrets();
  await Promise.all(
    SECRET_IDS.map(async (id) => {
      secrets[id] = await invoke<SecretStatus>("secret_status", { id }).catch(() => emptySecret(id));
    }),
  );
  return secrets;
}

export const useSettingsStore = create<SettingsState>((set, get) => ({
  settings: defaultSettings,
  loaded: false,
  open: false,
  section: "services",
  secrets: emptySecrets(),
  tests: {},
  busy: null,
  settingsPath: null,
  error: null,
  notice: null,

  load: async () => {
    if (!tauriAvailable()) {
      set({ loaded: true });
      return;
    }
    try {
      const [settings, settingsPath, secrets] = await Promise.all([
        invoke<Settings>("settings_get"),
        invoke<string | null>("settings_path").catch(() => null),
        readSecrets(),
      ]);
      setTmdbConfigured(secrets.tmdb.configured && settings.services.tmdb.enabled);
      set({
        settings: mergeSettings(defaultSettings, settings),
        secrets,
        settingsPath,
        loaded: true,
      });

      // Migración: la key que antes vivía en localStorage pasa al Credential Manager.
      const legacy = window.localStorage.getItem(LEGACY_ALDEBRID_KEY);
      if (legacy?.trim() && !secrets.alldebrid.configured) {
        try {
          const status = await invoke<SecretStatus>("secret_set", {
            id: "alldebrid",
            value: legacy.trim(),
          });
          set((state) => ({ secrets: { ...state.secrets, alldebrid: status } }));
          window.localStorage.removeItem(LEGACY_ALDEBRID_KEY);
          set({ notice: "Tu key de AllDebrid se ha movido al Administrador de credenciales." });
        } catch (error) {
          set({ error: errorMessage(error, "no pude migrar la key de AllDebrid") });
        }
      } else if (legacy !== null) {
        window.localStorage.removeItem(LEGACY_ALDEBRID_KEY);
      }

      // Catálogos guardados: se aplican al arrancar (los que estén activos).
      void useCatalogStore.getState().applyCatalogs(get().settings.catalogs);
    } catch (error) {
      set({ loaded: true, error: errorMessage(error, "no pude cargar los ajustes") });
    }
  },

  patch: async (partial) => {
    const next = mergeSettings(get().settings, partial);
    set({ settings: next });
    await get().save(next);
  },

  save: async (next) => {
    if (!tauriAvailable()) {
      set({ settings: next });
      return;
    }
    try {
      const saved = await invoke<Settings>("settings_save", { next });
      // El backend normaliza (caché, catálogos duplicados…): nos quedamos con su versión.
      setTmdbConfigured(get().secrets.tmdb.configured && saved.services.tmdb.enabled);
      set({ settings: mergeSettings(defaultSettings, saved), error: null });
    } catch (error) {
      set({ error: errorMessage(error, "no pude guardar los ajustes") });
    }
  },

  refreshSecret: async (id) => {
    if (!tauriAvailable()) return;
    try {
      const status = await invoke<SecretStatus>("secret_status", { id });
      set((state) => ({ secrets: { ...state.secrets, [id]: status } }));
      if (id === TMDB_SECRET) {
        setTmdbConfigured(status.configured && get().settings.services.tmdb.enabled);
      }
    } catch {
      /* sin keyring: la tarjeta se queda como estaba */
    }
  },

  saveSecret: async (id, value) => {
    if (!tauriAvailable()) {
      set({ error: "Abre la app con npm run tauri dev para guardar claves." });
      return false;
    }
    set({ busy: id, error: null, notice: null });
    try {
      const status = await invoke<SecretStatus>("secret_set", { id, value });
      set((state) => ({
        secrets: { ...state.secrets, [id]: status },
        busy: null,
        tests: { ...state.tests, [id]: undefined },
        notice: "Clave guardada en este equipo.",
      }));
      if (id === TMDB_SECRET) {
        clearTmdbCache();
        setTmdbConfigured(status.configured && get().settings.services.tmdb.enabled);
        void useCatalogStore.getState().refreshRows(true);
      }
      return true;
    } catch (error) {
      set({ busy: null, error: errorMessage(error, "no pude guardar la clave") });
      return false;
    }
  },

  clearSecret: async (id) => {
    if (!tauriAvailable()) return;
    set({ busy: id, error: null, notice: null });
    try {
      const status = await invoke<SecretStatus>("secret_clear", { id });
      set((state) => ({
        secrets: { ...state.secrets, [id]: status },
        busy: null,
        tests: { ...state.tests, [id]: undefined },
        notice:
          status.configured && status.source === "env"
            ? "Borrada del sistema; sigue disponible desde el .env de desarrollo."
            : "Cuenta desconectada de este equipo.",
      }));
      if (id === TMDB_SECRET) {
        clearTmdbCache();
        setTmdbConfigured(false);
        void useCatalogStore.getState().refreshRows(true);
      }
    } catch (error) {
      set({ busy: null, error: errorMessage(error, "no pude borrar la clave") });
    }
  },

  testService: async (id) => {
    if (!tauriAvailable()) {
      set({ error: "Abre la app con npm run tauri dev para probar la conexión." });
      return;
    }
    set((state) => ({ tests: { ...state.tests, [id]: "testing" } }));
    try {
      const result = await invoke<TestResult>("service_test", { id });
      set((state) => ({ tests: { ...state.tests, [id]: result } }));
    } catch (error) {
      set((state) => ({
        tests: { ...state.tests, [id]: errorMessage(error, "la prueba falló") },
      }));
    }
  },

  setOpen: (open, section) =>
    set((state) => ({ open, section: section ?? state.section, error: null, notice: null })),

  setSection: (section) => set({ section, error: null, notice: null }),

  setActiveProvider: async (id) => {
    const { settings } = get();
    await get().patch({ services: { ...settings.services, debrid: { active: id } } });
    set({ notice: `Ahora los magnets se resuelven con ${providerName(id)}.` });
  },

  setSpeakerLayout: async (layout) => {
    const previous = get().settings;
    if (previous.player.speakerLayout === layout) return;
    set({
      settings: { ...previous, player: { ...previous.player, speakerLayout: layout } },
      error: null,
    });
    if (!tauriAvailable()) return;
    try {
      await invoke("player_set_speaker_layout", { layout });
    } catch (error) {
      // El estado optimista se deshace: mpv no aceptó el cambio.
      set({ settings: previous, error: errorMessage(error, "no pude cambiar la salida de audio") });
    }
  },

  setEqPreset: async (preset) => {
    const previous = get().settings;
    if (previous.player.speakerLayout === "passthrough") {
      set({ error: "La ecualización no está disponible en modo Passthrough" });
      return;
    }
    if (previous.player.eqPreset === preset) return;
    set({
      settings: { ...previous, player: { ...previous.player, eqPreset: preset } },
      error: null,
    });
    if (!tauriAvailable()) return;
    try {
      await invoke("set_mpv_eq_preset", { preset });
    } catch (error) {
      set({ settings: previous, error: errorMessage(error, "no pude cambiar la ecualización") });
    }
  },

  setAudioDevice: async (device) => {
    const previous = get().settings;
    if (previous.player.audioDevice === device) return;
    set({
      settings: { ...previous, player: { ...previous.player, audioDevice: device } },
      error: null,
    });
    if (!tauriAvailable()) return;
    try {
      await invoke("player_set_audio_device", { device });
    } catch (error) {
      // El estado optimista se deshace: mpv no aceptó el dispositivo.
      set({ settings: previous, error: errorMessage(error, "no pude cambiar el dispositivo de audio") });
    }
  },

  setAudioExclusive: async (mode) => {
    const previous = get().settings;
    if (previous.player.audioExclusive === mode) return;
    set({
      settings: { ...previous, player: { ...previous.player, audioExclusive: mode } },
      error: null,
    });
    if (!tauriAvailable()) return;
    try {
      await invoke("player_set_audio_exclusive", { mode });
    } catch (error) {
      // El estado optimista se deshace: mpv no aceptó el modo exclusivo.
      set({ settings: previous, error: errorMessage(error, "no pude cambiar el modo exclusivo") });
    }
  },

  finishOnboarding: async () => {
    await get().patch({ firstRun: false });
  },

  restartOnboarding: async () => {
    await get().patch({ firstRun: true });
    set({ open: false });
  },

  resetAll: async () => {
    if (!tauriAvailable()) return;
    set({ error: null, notice: null });
    try {
      await Promise.all(SECRET_IDS.map((id) => invoke("secret_clear", { id }).catch(() => null)));
      const settings = await invoke<Settings>("settings_reset");
      // En desarrollo el `.env` sigue sirviendo de respaldo: preguntamos el
      // estado real en vez de asumir que no hay nada conectado.
      const secrets = await readSecrets();
      clearTmdbCache();
      setTmdbConfigured(secrets.tmdb.configured && settings.services.tmdb.enabled);
      set({ settings, secrets, tests: {}, notice: "Ajustes y cuentas restablecidos." });
      void useCatalogStore.getState().refreshRows(true);
    } catch (error) {
      set({ error: errorMessage(error, "no pude restablecer los ajustes") });
    }
  },

  setError: (error) => set({ error }),
  setNotice: (notice) => set({ notice }),
}));

/** Abre el panel de ajustes (también desde otros componentes sin hooks). */
export function openSettings(section?: SettingsSection): void {
  useSettingsStore.getState().setOpen(true, section);
}

export function providerName(id: DebridProviderId): string {
  return DEBRID_PROVIDERS.find((provider) => provider.id === id)?.name ?? id;
}

/** Proveedor conectado y activado (clave guardada y toggle encendido). */
export function providerReady(state: SettingsState, id: DebridProviderId): boolean {
  return state.secrets[id]?.configured === true && state.settings.services[id]?.enabled === true;
}

/** Proveedor configurado que se usará en la práctica (misma lógica que Rust). */
export function effectiveProvider(state: SettingsState): DebridProviderId | null {
  const chosen = state.settings.services.debrid?.active ?? "alldebrid";
  const order: DebridProviderId[] = [
    chosen,
    ...DEBRID_PROVIDERS.map((provider) => provider.id).filter((id) => id !== chosen),
  ];
  return order.find((id) => providerReady(state, id)) ?? null;
}

/** ¿Hay algún servicio debrid utilizable? */
export function debridReady(): boolean {
  return effectiveProvider(useSettingsStore.getState()) !== null;
}

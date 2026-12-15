import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { AUDIO_EXCLUSIVE_MODES, EQ_DISABLED_HINT, EQ_PRESETS, SPEAKER_LAYOUTS, type AudioDevice } from "../../lib/audio";
import { PLAYBACK_QUALITY_OPTIONS } from "../../lib/quality";
import { errorMessage, tauriAvailable } from "../../lib/tauri";
import {
  catalogAuthStatus,
  hasCredentials,
  setCatalogAuth,
  type CatalogAuthStatus,
} from "../../services/catalog";
import type { ImportKind, ImportedSubfolder } from "../../services/folderImport";
import { isTmdbConfigured, searchTitles, type CatalogItem } from "../../services/tmdb";
import { useCatalogStore } from "../../store/catalogStore";
import {
  DEBRID_PROVIDERS,
  NEWZNAB_SECRET,
  TRAKT_SECRET,
  TMDB_SECRET,
  defaultSettings,
  useSettingsStore,
  type CatalogProfile,
  type ExtraAddon,
  type DebridProviderId,
  type PlayerPrefs,
  type Settings,
} from "../../store/settingsStore";
import { AlertIcon, BoltIcon, CheckIcon, DatabaseIcon, RefreshIcon, ShieldIcon, TrashIcon } from "../Icons";
import {
  Card,
  ChoicePills,
  GhostButton,
  SectionHeader,
  SecretField,
  ServiceCard,
  SettingRow,
  StatusPill,
  Toggle,
} from "./SettingsControls";

// ---------------------------------------------------------------------------
// Servicios
// ---------------------------------------------------------------------------

/** Toggle de un proveedor concreto dentro de `services`. */
function patchProvider(
  settings: Settings,
  id: DebridProviderId,
  enabled: boolean,
): Settings {
  return {
    ...settings,
    services: { ...settings.services, [id]: { enabled } },
  };
}

function DebridCard({ meta }: { meta: (typeof DEBRID_PROVIDERS)[number] }) {
  const settings = useSettingsStore((state) => state.settings);
  const secret = useSettingsStore((state) => state.secrets[meta.id]);
  const patch = useSettingsStore((state) => state.patch);
  const setActiveProvider = useSettingsStore((state) => state.setActiveProvider);

  const active = settings.services.debrid.active === meta.id;
  const enabled = settings.services[meta.id]?.enabled ?? true;
  const usable = secret.configured && enabled;

  const tone = active && usable ? "ok" : secret.configured ? "warn" : "muted";
  const label = active && usable
    ? "Activo"
    : secret.configured
      ? enabled ? "Conectado" : "Desactivado"
      : "Sin conectar";

  return (
    <ServiceCard name={meta.name} description={meta.blurb} tone={tone} statusLabel={label}>
      <SecretField
        id={meta.id}
        placeholder={meta.placeholder}
        hint={meta.hint}
        docsLabel="Consíguela en"
        docsValue={meta.keySite}
      />

      <div className="mt-4 border-t border-white/[0.06] pt-1">
        <SettingRow
          title="Permitir este servicio"
          description="Si lo desactivas, la app ni lo intenta aunque la clave siga guardada."
          last={active && usable}
        >
          <Toggle
            label={`Permitir ${meta.name}`}
            checked={enabled}
            onChange={(value) => void patch(patchProvider(settings, meta.id, value))}
          />
        </SettingRow>

        {!(active && usable) && (
          <SettingRow
            last
            title="Usar para magnets"
            description={
              usable
                ? "Pasa a resolver los enlaces magnet con este servicio."
                : "Guarda la clave primero para poder activarlo."
            }
          >
            <GhostButton
              tone={usable ? "primary" : "neutral"}
              onClick={() => void setActiveProvider(meta.id)}
              disabled={!usable}
            >
              {active ? "Ya es el activo" : "Activar"}
            </GhostButton>
          </SettingRow>
        )}
      </div>
    </ServiceCard>
  );
}

function TraktCard() {
  const settings = useSettingsStore((state) => state.settings);
  const secrets = useSettingsStore((state) => state.secrets);
  const patch = useSettingsStore((state) => state.patch);
  const trakt = settings.services.trakt;
  const connected = secrets.trakt.configured && trakt.enabled && trakt.clientId.trim().length > 0;
  return (
    <ServiceCard
      name="Trakt"
      description="Guarda el minuto exacto en este dispositivo y, si pegas un access token, lo sincroniza con tu cuenta."
      tone={connected ? "ok" : secrets.trakt.configured ? "warn" : "muted"}
      statusLabel={connected ? "Conectado" : secrets.trakt.configured ? "Falta el client id" : "Sin conectar"}
    >
      <label className="mb-3 block">
        <span className="mb-1 block text-[10px] font-semibold uppercase tracking-[0.14em] text-white/35">
          Client ID
        </span>
        <input
          value={trakt.clientId}
          onChange={(event) =>
            void patch({
              services: { ...settings.services, trakt: { ...trakt, clientId: event.target.value } },
            })
          }
          placeholder="Client id de tu app en trakt.tv/oauth/applications"
          spellCheck={false}
          className="h-9 w-full rounded-xl border border-white/10 bg-black/40 px-3 font-mono text-[11px] text-white outline-none transition placeholder:text-white/25 focus:border-indigo-400/50"
        />
      </label>
      <SecretField
        id={TRAKT_SECRET}
        placeholder="Access token de Trakt"
        hint="Se guarda en el almacén de la app, no en settings.json."
      />
      <div className="mt-4 border-t border-white/[0.06] pt-1">
        <SettingRow
          last
          title="Sincronizar con Trakt"
          description="Scrobble mientras ves y la fila Continuar viendo al abrir la app."
        >
          <Toggle
            label="Sincronizar con Trakt"
            checked={trakt.enabled}
            onChange={(value) =>
              void patch({ services: { ...settings.services, trakt: { ...trakt, enabled: value } } })
            }
          />
        </SettingRow>
      </div>
    </ServiceCard>
  );
}

export function ServicesSection() {
  const secrets = useSettingsStore((state) => state.secrets);
  const settings = useSettingsStore((state) => state.settings);
  const patch = useSettingsStore((state) => state.patch);
  const setActiveProvider = useSettingsStore((state) => state.setActiveProvider);

  const tmdb = secrets.tmdb;
  const tmdbActive = tmdb.configured && settings.services.tmdb.enabled;

  const chosen = settings.services.debrid.active;
  const order: DebridProviderId[] = [
    chosen,
    ...DEBRID_PROVIDERS.map((provider) => provider.id).filter((id) => id !== chosen),
  ];
  const ready = (id: DebridProviderId) =>
    secrets[id].configured && (settings.services[id]?.enabled ?? true);
  const effective = order.find(ready) ?? null;
  const chosenName = DEBRID_PROVIDERS.find((provider) => provider.id === chosen)?.name ?? chosen;
  const effectiveName = DEBRID_PROVIDERS.find((provider) => provider.id === effective)?.name ?? null;

  return (
    <section>
      <SectionHeader
        title="Servicios"
        description={
          import.meta.env.DEV
            ? "Modo desarrollo: este perfil no hereda los servicios ni las API keys de la app instalada. Las claves que guardes aquí viven en un almacén aparte. El .env de esta carpeta es un atajo local y no viaja con el repositorio."
            : "Conecta tus cuentas. Cada clave se guarda en el Administrador de credenciales de Windows, solo en este PC y solo para tu usuario: el instalador no lleva ninguna y no se comparte con otros equipos."
        }
      />

      <div className="space-y-4">
        <Card>
          <div className="flex items-start justify-between gap-4">
            <div>
              <p className="text-[12.5px] font-semibold text-white">Servicio para magnets</p>
              <p className="mt-0.5 text-[11px] leading-relaxed text-white/40">
                Elige con qué cuenta se desbloquean los enlaces magnet. Si el elegido no tiene clave, se usa el
                primero conectado.
              </p>
            </div>
            {effective ? (
              <StatusPill tone="ok">
                <span className="flex items-center gap-1">
                  <CheckIcon className="h-2.5 w-2.5" />
                  {effectiveName}
                </span>
              </StatusPill>
            ) : (
              <StatusPill tone="muted">Sin conectar</StatusPill>
            )}
          </div>

          <div className="mt-4 grid grid-cols-3 gap-2">
            {DEBRID_PROVIDERS.map((provider) => {
              const selected = provider.id === chosen;
              const connected = secrets[provider.id].configured;
              return (
                <button
                  key={provider.id}
                  type="button"
                  onClick={() => void setActiveProvider(provider.id)}
                  className={`flex items-center justify-center gap-2 rounded-xl border px-3 py-2.5 text-[11.5px] font-medium transition ${
                    selected
                      ? "border-indigo-400/40 bg-gradient-to-br from-indigo-500/20 to-purple-500/10 text-white"
                      : "border-white/10 bg-white/[0.03] text-white/55 hover:border-white/20 hover:bg-white/[0.06] hover:text-white/80"
                  }`}
                >
                  <span
                    className={`h-1.5 w-1.5 shrink-0 rounded-full ${
                      connected ? "bg-emerald-400" : "bg-white/20"
                    }`}
                  />
                  {provider.name}
                </button>
              );
            })}
          </div>

          {effective && effective !== chosen && (
            <p className="mt-3 rounded-lg border border-amber-400/20 bg-amber-500/[0.07] px-3 py-2 text-[10.5px] leading-relaxed text-amber-100/85">
              Ahora mismo se usa <strong className="font-semibold">{effectiveName}</strong> porque {chosenName} no
              tiene clave guardada.
            </p>
          )}
        </Card>

        {DEBRID_PROVIDERS.filter((provider) => provider.id === "torbox" || provider.id === "alldebrid").map((provider) => (
          <DebridCard key={provider.id} meta={provider} />
        ))}

        {(secrets.torbox.configured || secrets.alldebrid.configured) && (
          <p className="rounded-xl border border-emerald-400/20 bg-emerald-500/[0.07] px-3 py-2 text-[11px] leading-relaxed text-emerald-100/90">
            Activa automáticamente: Torrentio ES, Torrentio, Peerflix, Comet y Torz
          </p>
        )}

        <ServiceCard
          name="TMDB"
          description="Carátulas, sinopsis y notas. Sin TMDB la Home muestra el catálogo de ejemplo."
          tone={tmdbActive ? "ok" : tmdb.configured ? "warn" : "muted"}
          statusLabel={tmdbActive ? "Conectado" : tmdb.configured ? "Desactivado" : "Sin conectar"}
        >
          <SecretField
            id={TMDB_SECRET}
            placeholder="Token v4 (eyJ…) o API key v3 de 32 caracteres"
            hint="Las peticiones salen desde la app, no desde el navegador: la key nunca se escribe en el código ni viaja en el instalador."
            docsLabel="Consíguela gratis en"
            docsValue="themoviedb.org/settings/api"
          />
          <div className="mt-4 border-t border-white/[0.06] pt-1">
            <SettingRow
              last
              title="Usar TMDB"
              description="Si lo desactivas, la Home vuelve a los datos de ejemplo aunque la key siga guardada."
            >
              <Toggle
                label="Usar TMDB"
                checked={settings.services.tmdb.enabled}
                onChange={(value) =>
                  void patch({ services: { ...settings.services, tmdb: { enabled: value } } })
                }
              />
            </SettingRow>
          </div>
        </ServiceCard>

        <TraktCard />

        <details className="group rounded-2xl border border-white/10 bg-white/[0.02]">
          <summary className="cursor-pointer list-none px-4 py-3 text-[12.5px] font-semibold text-white/80 marker:content-none [&::-webkit-details-marker]:hidden">
            Opciones avanzadas de búsqueda (opcional)
          </summary>
          <div className="space-y-4 px-4 pb-4">
            {DEBRID_PROVIDERS.filter((provider) => provider.id === "realdebrid").map((provider) => (
              <DebridCard key={provider.id} meta={provider} />
            ))}
            <SourceAddonsCard />
          </div>
        </details>

        <Card className="border-indigo-400/15 bg-indigo-500/[0.05]">
          <p className="flex items-start gap-2.5 text-[11.5px] leading-relaxed text-white/50">
            <ShieldIcon className="mt-px h-4 w-4 shrink-0 text-indigo-300/80" />
            <span>
              Las claves se guardan con el usuario de Windows, así que dos personas con sesiones distintas en el mismo
              PC no comparten cuentas. Si compartís la misma sesión de Windows, sí las veríais: usa cuentas separadas en
              ese caso.
            </span>
          </p>
        </Card>
      </div>
    </section>
  );
}

function SourceAddonsCard() {
  const settings = useSettingsStore((state) => state.settings);
  const patch = useSettingsStore((state) => state.patch);
  const addons = settings.services.extraStremioAddons ?? [];
  const [zilean, setZilean] = useState(settings.services.zileanUrl ?? "");
  const [newznab, setNewznab] = useState(settings.services.newznabUrl ?? "");
  const [mediafusion, setMediafusion] = useState(settings.services.mediafusionUrl ?? "");
  const [aiostreams, setAiostreams] = useState(settings.services.aiostreamsUrl ?? "");
  const [url, setUrl] = useState("");
  const [name, setName] = useState("");

  useEffect(() => setZilean(settings.services.zileanUrl ?? ""), [settings.services.zileanUrl]);
  useEffect(() => setNewznab(settings.services.newznabUrl ?? ""), [settings.services.newznabUrl]);
  useEffect(() => setMediafusion(settings.services.mediafusionUrl ?? ""), [settings.services.mediafusionUrl]);
  useEffect(() => setAiostreams(settings.services.aiostreamsUrl ?? ""), [settings.services.aiostreamsUrl]);

  const saveServices = (next: Settings["services"]) => {
    void patch({ services: next });
  };

  const saveNewznab = () => {
    const clean = newznab.trim();
    if (clean === (settings.services.newznabUrl ?? "")) return;
    saveServices({ ...settings.services, newznabUrl: clean });
  };

  const saveZilean = () => {
    const clean = zilean.trim();
    if (clean === (settings.services.zileanUrl ?? "")) return;
    saveServices({ ...settings.services, zileanUrl: clean });
  };

  const saveMediafusion = () => {
    const clean = mediafusion.trim();
    if (clean === (settings.services.mediafusionUrl ?? "")) return;
    saveServices({ ...settings.services, mediafusionUrl: clean });
  };

  const saveAiostreams = () => {
    const clean = aiostreams.trim();
    if (clean === (settings.services.aiostreamsUrl ?? "")) return;
    saveServices({ ...settings.services, aiostreamsUrl: clean });
  };

  const add = () => {
    const clean = url.trim();
    if (!clean) return;
    if (addons.some((addon) => addon.url.trim() === clean)) return;
    saveServices({
      ...settings.services,
      extraStremioAddons: [...addons, { name: name.trim(), url: clean, enabled: true }],
    });
    setUrl("");
    setName("");
  };

  const update = (next: ExtraAddon[]) => {
    saveServices({ ...settings.services, extraStremioAddons: next });
  };

  return (
    <Card>
      <p className="text-[13px] font-semibold text-white">Índices y addons manuales</p>
      <p className="mt-1 mb-4 text-[11.5px] leading-relaxed text-white/40">
        Con TorBox o AllDebrid, Comet, Torz y MediaFusion ya se consultan solos. Aquí solo hace falta una URL si quieres
        otra instancia. Si acaba en <span className="font-mono text-white/55">/manifest.json</span>, se recorta sola.
      </p>

      <label className="mb-3 block">
        <span className="mb-1 block text-[10px] font-semibold uppercase tracking-[0.14em] text-white/35">
          AIOStreams URL
        </span>
        <input
          value={aiostreams}
          onChange={(event) => setAiostreams(event.target.value)}
          onBlur={saveAiostreams}
          onKeyDown={(event) => {
            if (event.key === "Enter") saveAiostreams();
          }}
          placeholder="https://…  (opcional)"
          spellCheck={false}
          className="h-9 w-full rounded-xl border border-white/10 bg-black/40 px-3 font-mono text-[11px] text-white outline-none transition placeholder:text-white/25 focus:border-indigo-400/50"
        />
      </label>

      <label className="mb-3 block">
        <span className="mb-1 block text-[10px] font-semibold uppercase tracking-[0.14em] text-white/35">
          MediaFusion URL
        </span>
        <input
          value={mediafusion}
          onChange={(event) => setMediafusion(event.target.value)}
          onBlur={saveMediafusion}
          onKeyDown={(event) => {
            if (event.key === "Enter") saveMediafusion();
          }}
          placeholder="Vacío = mediafusion.elfhosted.com"
          spellCheck={false}
          className="h-9 w-full rounded-xl border border-white/10 bg-black/40 px-3 font-mono text-[11px] text-white outline-none transition placeholder:text-white/25 focus:border-indigo-400/50"
        />
      </label>

      <label className="mb-4 block">
        <span className="mb-1 block text-[10px] font-semibold uppercase tracking-[0.14em] text-white/35">
          Zilean URL
        </span>
        <input
          value={zilean}
          onChange={(event) => setZilean(event.target.value)}
          onBlur={saveZilean}
          onKeyDown={(event) => {
            if (event.key === "Enter") saveZilean();
          }}
          placeholder="https://zilean…"
          spellCheck={false}
          className="h-9 w-full rounded-xl border border-white/10 bg-black/40 px-3 font-mono text-[11px] text-white outline-none transition placeholder:text-white/25 focus:border-indigo-400/50"
        />
      </label>

      <label className="mb-3 block">
        <span className="mb-1 block text-[10px] font-semibold uppercase tracking-[0.14em] text-white/35">
          Newznab URL
        </span>
        <input
          value={newznab}
          onChange={(event) => setNewznab(event.target.value)}
          onBlur={saveNewznab}
          onKeyDown={(event) => {
            if (event.key === "Enter") saveNewznab();
          }}
          placeholder="https://indexer…/api"
          spellCheck={false}
          className="h-9 w-full rounded-xl border border-white/10 bg-black/40 px-3 font-mono text-[11px] text-white outline-none transition placeholder:text-white/25 focus:border-indigo-400/50"
        />
      </label>
      <div className="mb-4">
        <SecretField id={NEWZNAB_SECRET} placeholder="API key de Newznab" hint="Se guarda en el Administrador de credenciales, no en settings.json." />
      </div>

      <p className="mb-2 text-[10px] font-semibold uppercase tracking-[0.14em] text-white/35">
        Addons Stremio manuales
      </p>
      <p className="mb-3 text-[11px] leading-relaxed text-white/35">
        Comet, AIOStreams, Torz o Sootio. El nombre es opcional.
      </p>
      <div className="mb-3 flex flex-wrap items-end gap-2">
        <label className="min-w-[16rem] flex-1">
          <span className="mb-1 block text-[10px] font-semibold uppercase tracking-[0.14em] text-white/35">
            URL
          </span>
          <input
            value={url}
            onChange={(event) => setUrl(event.target.value)}
            placeholder="https://…/manifest.json"
            spellCheck={false}
            className="h-9 w-full rounded-xl border border-white/10 bg-black/40 px-3 font-mono text-[11px] text-white outline-none transition placeholder:text-white/25 focus:border-indigo-400/50"
          />
        </label>
        <label className="w-36">
          <span className="mb-1 block text-[10px] font-semibold uppercase tracking-[0.14em] text-white/35">
            Nombre
          </span>
          <input
            value={name}
            onChange={(event) => setName(event.target.value)}
            placeholder="Comet"
            className="h-9 w-full rounded-xl border border-white/10 bg-black/40 px-3 text-[11.5px] text-white outline-none transition placeholder:text-white/25 focus:border-indigo-400/50"
          />
        </label>
        <GhostButton tone="primary" onClick={add} disabled={!url.trim()}>
          Añadir
        </GhostButton>
      </div>

      {addons.length === 0 ? (
        <p className="rounded-xl border border-dashed border-white/10 bg-white/[0.02] px-4 py-5 text-center text-[11.5px] text-white/40">
          Sin addons extra. MediaFusion, si lo tenías guardado, sigue consultándose.
        </p>
      ) : (
        <div className="flex flex-col gap-1.5">
          {addons.map((addon) => (
            <div
              key={addon.url}
              className="flex flex-wrap items-center gap-3 rounded-xl border border-white/[0.07] bg-white/[0.02] px-3 py-2.5"
            >
              <Toggle
                label={`Activar ${addon.name || addon.url}`}
                checked={addon.enabled}
                onChange={(value) =>
                  update(addons.map((entry) => (entry.url === addon.url ? { ...entry, enabled: value } : entry)))
                }
              />
              <div className="min-w-0 flex-1">
                <p className="truncate text-[12px] text-white/80">{addon.name || "Addon"}</p>
                <p className="truncate font-mono text-[10px] text-white/30">{addon.url}</p>
              </div>
              <GhostButton
                tone="danger"
                onClick={() => update(addons.filter((entry) => entry.url !== addon.url))}
              >
                <span className="flex items-center gap-1">
                  <TrashIcon className="h-3 w-3" />
                  Quitar
                </span>
              </GhostButton>
            </div>
          ))}
        </div>
      )}
    </Card>
  );
}

// ---------------------------------------------------------------------------
// Reproducción
// ---------------------------------------------------------------------------

function TextPref({
  title,
  description,
  value,
  property,
  onCommit,
}: {
  title: string;
  description: string;
  value: string;
  property: "alang" | "slang";
  onCommit: (value: string) => void;
}) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);

  const commit = () => {
    const next = draft.trim();
    if (!next || next === value) {
      setDraft(value);
      return;
    }
    onCommit(next);
    if (tauriAvailable()) {
      void invoke("player_set_string", { property, value: next }).catch(() => undefined);
    }
  };

  return (
    <SettingRow title={title} description={description}>
      <input
        value={draft}
        onChange={(event) => setDraft(event.target.value)}
        onBlur={commit}
        onKeyDown={(event) => {
          if (event.key === "Enter") (event.target as HTMLInputElement).blur();
        }}
        spellCheck={false}
        className="h-8 w-72 rounded-lg border border-white/10 bg-black/40 px-2.5 font-mono text-[11px] text-white/80 outline-none transition focus:border-indigo-400/50"
      />
    </SettingRow>
  );
}

export function PlaybackSection() {
  const player = useSettingsStore((state) => state.settings.player);
  const patch = useSettingsStore((state) => state.patch);
  const setSpeakerLayout = useSettingsStore((state) => state.setSpeakerLayout);
  const setEqPreset = useSettingsStore((state) => state.setEqPreset);
  const setAudioDevice = useSettingsStore((state) => state.setAudioDevice);
  const setAudioExclusive = useSettingsStore((state) => state.setAudioExclusive);

  // Dispositivos de salida que reporta mpv (WASAPI/HDMI, etc.).
  const [devices, setDevices] = useState<AudioDevice[]>([]);
  useEffect(() => {
    if (!tauriAvailable()) return;
    let cancelled = false;
    void invoke<AudioDevice[]>("audio_devices")
      .then((list) => {
        if (!cancelled) setDevices(list);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, []);

  const update = (partial: Partial<PlayerPrefs>) =>
    void patch({ player: { ...player, ...partial } });

  const passthrough = player.speakerLayout === "passthrough";

  // Si el dispositivo guardado ya no aparece (TV apagada), se muestra igual.
  const selectedExists =
    !player.audioDevice || devices.some((device) => device.name === player.audioDevice);

  return (
    <section>
      <SectionHeader
        title="Reproducción"
        description="Cómo se comporta libmpv con tu equipo. La salida de audio y la ecualización se aplican en caliente; la decodificación y la caché se leen al arrancar la app."
      />

      <Card>
        <div className="-my-1">
          <div className="border-b border-white/[0.06] py-4">
            <p className="text-[12.5px] font-medium text-white/85">Dispositivo de salida</p>
            <p className="mt-0.5 text-[11px] leading-relaxed text-white/35">
              Por dónde sale el sonido. Para el HDMI/TV (y su barra de sonido vía eARC) elige la
              salida de la GPU o de la TV, no la de Realtek.
            </p>
            <div className="mt-3">
              <select
                value={player.audioDevice}
                onChange={(event) => void setAudioDevice(event.target.value)}
                className="h-8 w-full max-w-md rounded-lg border border-white/10 bg-black/40 px-2 text-[11.5px] text-white/80 outline-none focus:border-indigo-400/50"
              >
                <option value="">Por defecto del sistema</option>
                {!selectedExists && (
                  <option value={player.audioDevice}>{player.audioDevice} (no disponible)</option>
                )}
                {devices.map((device) => (
                  <option key={device.name} value={device.name}>
                    {device.description || device.name}
                  </option>
                ))}
              </select>
            </div>
          </div>

          <div className="border-b border-white/[0.06] py-4">
            <p className="text-[12.5px] font-medium text-white/85">Sistema de altavoces</p>
            <p className="mt-0.5 text-[11px] leading-relaxed text-white/35">
              Cómo entrega mpv el audio: mezcla a 2.0, canales surround o bitstream directo al
              receptor.
            </p>
            <div className="mt-3">
              <ChoicePills
                options={SPEAKER_LAYOUTS}
                value={player.speakerLayout}
                onChange={(layout) => void setSpeakerLayout(layout)}
                columns={3}
              />
            </div>
          </div>

          <div className="border-b border-white/[0.06] py-4">
            <p className="text-[12.5px] font-medium text-white/85">Modo exclusivo (WASAPI)</p>
            <p className="mt-0.5 text-[11px] leading-relaxed text-white/35">
              En exclusiva, mpv se queda con la salida y envía el bitstream sin que Windows lo
              remuestree. Es lo que deja pasar AC3/DTS/TrueHD intactos a la barra por HDMI/eARC.
            </p>
            <div className="mt-3">
              <ChoicePills
                options={AUDIO_EXCLUSIVE_MODES}
                value={player.audioExclusive}
                onChange={(mode) => void setAudioExclusive(mode)}
                columns={3}
              />
              {passthrough && player.audioExclusive === "never" && (
                <p className="mt-2 text-[10.5px] text-amber-200/80">
                  Con «Nunca» no hay modo exclusivo, así que el bitstream se decodificará a PCM: la
                  barra no recibirá AC3/DTS/TrueHD puros.
                </p>
              )}
            </div>
          </div>

          <div className="border-b border-white/[0.06] py-4">
            <p className="text-[12.5px] font-medium text-white/85">Ecualización por defecto</p>
            <p className="mt-0.5 text-[11px] leading-relaxed text-white/35">
              Se aplica a todo lo que reproduzcas y también se puede cambiar en vivo desde el
              reproductor.
            </p>
            <div className="mt-3">
              <ChoicePills
                options={EQ_PRESETS}
                value={player.eqPreset}
                onChange={(preset) => void setEqPreset(preset)}
                disabled={passthrough}
                columns={4}
              />
              {passthrough && (
                <p className="mt-2 text-[10.5px] text-amber-200/80">{EQ_DISABLED_HINT}</p>
              )}
            </div>
          </div>

          <div className="border-b border-white/[0.06] py-4">
            <p className="text-[12.5px] font-medium text-white/85">
              Calidad máxima (Modo Ahorro de Datos)
            </p>
            <p className="mt-0.5 text-[11px] leading-relaxed text-white/35">
              Techo al pulsar Reproducir: no se elige ninguna fuente por encima. Con 1080p o 720p
              se prefieren encodes ligeros (HEVC/x265/MicroHD) y mpv adelanta menos datos, así que
              también sirve con una conexión compartida o de móvil.
            </p>
            <div className="mt-3">
              <ChoicePills
                options={PLAYBACK_QUALITY_OPTIONS}
                value={player.maxPlaybackQuality}
                onChange={(value) => update({ maxPlaybackQuality: value })}
                columns={3}
                compact
              />
            </div>
          </div>

          <SettingRow
            title="Reproducción rápida"
            description="Al pulsar Reproducir, lanza sola la mejor fuente en castellano que ya esté en caché (catálogo, luego tu nube, luego debrid) en 1080p o 2160p. Si no hay ninguna, se abre la lista."
          >
            <Toggle
              label="Reproducción rápida"
              checked={player.autoplayBestEs}
              onChange={(value) => update({ autoplayBestEs: value })}
            />
          </SettingRow>

          <SettingRow
            title="Decodificación por hardware"
            description="Usa la GPU (hwdec auto-safe) para 4K HDR. Se aplica al reiniciar la app."
          >
            <Toggle
              label="Decodificación por hardware"
              checked={player.hardwareDecoding}
              onChange={(value) => update({ hardwareDecoding: value })}
            />
          </SettingRow>

          <SettingRow title="Caché de streaming" description="Memoria RAM para adelantar el buffer. Se aplica al reiniciar.">
            <select
              value={player.cacheMib}
              onChange={(event) => update({ cacheMib: Number(event.target.value) })}
              className="h-8 rounded-lg border border-white/10 bg-black/40 px-2 text-[11.5px] text-white/80 outline-none focus:border-indigo-400/50"
            >
              {[128, 256, 512, 1024, 2048].map((value) => (
                <option key={value} value={value}>
                  {value} MiB
                </option>
              ))}
            </select>
          </SettingRow>

          <TextPref
            title="Idioma de audio preferido"
            description="Orden de preferencia separado por comas (se aplica en caliente)."
            value={player.audioLang}
            property="alang"
            onCommit={(value) => update({ audioLang: value })}
          />

          <TextPref
            title="Idioma de subtítulos preferido"
            description="Solo se usan al activar subtítulos desde el reproductor."
            value={player.subLang}
            property="slang"
            onCommit={(value) => update({ subLang: value })}
          />
        </div>
      </Card>
    </section>
  );
}

// ---------------------------------------------------------------------------
// Catálogo
// ---------------------------------------------------------------------------

const slugOf = (url: string): string => {
  const tail = url.split("/").filter(Boolean).pop() ?? url;
  const slug = tail.replace(/[^a-zA-Z0-9]/g, "").slice(0, 24).toLowerCase();
  return slug || `cat${url.length}`;
};

export function CatalogSection() {
  const nebula = useSettingsStore((state) => state.settings.nebula ?? defaultSettings.nebula);
  const catalogs = useSettingsStore((state) => state.settings.catalogs);
  const patch = useSettingsStore((state) => state.patch);
  const applyCatalogs = useCatalogStore((state) => state.applyCatalogs);
  const syncNebulaCatalog = useCatalogStore((state) => state.syncNebulaCatalog);
  const catalogStatus = useCatalogStore((state) => state.catalogStatus);
  const nebulaStatus = useCatalogStore((state) => state.nebulaStatus);
  const loaded = useCatalogStore((state) => state.catalogUrl);

  const [url, setUrl] = useState("");
  const [label, setLabel] = useState("");
  const [apikey, setApikey] = useState("");
  const [token, setToken] = useState("");
  const [auth, setAuth] = useState<Record<string, CatalogAuthStatus>>({});
  const [editing, setEditing] = useState<string | null>(null);

  // Solo se pregunta el estado (existe / no existe y máscara): nunca el valor.
  useEffect(() => {
    if (catalogs.length === 0) {
      setAuth({});
      return;
    }
    let cancelled = false;
    void Promise.all(
      catalogs.map(async (profile) => [profile.id, await catalogAuthStatus(profile.id)] as const),
    ).then((rows) => {
      if (!cancelled) setAuth(Object.fromEntries(rows));
    });
    return () => {
      cancelled = true;
    };
  }, [catalogs]);

  const persist = async (next: CatalogProfile[]) => {
    await patch({ catalogs: next });
    await applyCatalogs(next);
  };

  const add = async () => {
    const clean = url.trim();
    if (!clean) return;
    if (catalogs.some((profile) => profile.url === clean)) return;

    // Dos catálogos con el mismo nombre de archivo no deben compartir secretos.
    const base = slugOf(clean);
    const id = catalogs.some((profile) => profile.id === base) ? `${base}-${catalogs.length + 1}` : base;
    const next = [...catalogs, { id, url: clean, label: label.trim(), enabled: true }];

    // Las credenciales necesitan el perfil ya guardado en Rust.
    await patch({ catalogs: next });
    if (tauriAvailable() && (apikey.trim() || token.trim())) {
      try {
        const status = await setCatalogAuth(id, {
          apikey: apikey.trim(),
          token: token.trim(),
        });
        setAuth((previous) => ({ ...previous, [id]: status }));
      } catch (error) {
        useSettingsStore.setState({ error: errorMessage(error, "no pude guardar las credenciales") });
      }
    }
    await applyCatalogs(next);
    setUrl("");
    setLabel("");
    setApikey("");
    setToken("");
  };

  return (
    <section>
      <SectionHeader
        title="Catálogo"
        description="Orígenes JSON con tus fuentes (tmdbId + sources). Se combinan con el catálogo de ejemplo; puedes activar varios a la vez. Un catálogo de Supabase necesita su API key y el token: se guardan en el Administrador de credenciales y nunca en settings.json."
      />

      <Card>
        <div className="mb-4 flex flex-wrap items-end gap-2">
          <label className="min-w-[16rem] flex-1">
            <span className="mb-1 block text-[10px] font-semibold uppercase tracking-[0.14em] text-white/35">
              URL o ruta
            </span>
            <input
              value={url}
              onChange={(event) => setUrl(event.target.value)}
              placeholder="https://…/catalogo.json  ·  C:\ruta\catalogo.json"
              spellCheck={false}
              className="h-9 w-full rounded-xl border border-white/10 bg-black/40 px-3 font-mono text-[11px] text-white outline-none transition placeholder:text-white/25 focus:border-indigo-400/50"
            />
          </label>
          <label className="w-40">
            <span className="mb-1 block text-[10px] font-semibold uppercase tracking-[0.14em] text-white/35">
              Nombre
            </span>
            <input
              value={label}
              onChange={(event) => setLabel(event.target.value)}
              placeholder="Opcional"
              className="h-9 w-full rounded-xl border border-white/10 bg-black/40 px-3 text-[11.5px] text-white outline-none transition placeholder:text-white/25 focus:border-indigo-400/50"
            />
          </label>
          <GhostButton tone="primary" onClick={() => void add()} disabled={!url.trim()}>
            Añadir
          </GhostButton>
        </div>

        <div className="mb-2 grid gap-2 sm:grid-cols-2">
          <label>
            <span className="mb-1 block text-[10px] font-semibold uppercase tracking-[0.14em] text-white/35">
              API key · solo catálogos privados
            </span>
            <input
              type="password"
              value={apikey}
              onChange={(event) => setApikey(event.target.value)}
              placeholder="anon key de Supabase"
              autoComplete="off"
              spellCheck={false}
              className="h-9 w-full rounded-xl border border-white/10 bg-black/40 px-3 font-mono text-[11px] text-white outline-none transition placeholder:text-white/25 focus:border-indigo-400/50"
            />
          </label>
          <label>
            <span className="mb-1 block text-[10px] font-semibold uppercase tracking-[0.14em] text-white/35">
              Token · solo catálogos privados
            </span>
            <input
              type="password"
              value={token}
              onChange={(event) => setToken(event.target.value)}
              placeholder="JWT que viaja como Authorization: Bearer"
              autoComplete="off"
              spellCheck={false}
              className="h-9 w-full rounded-xl border border-white/10 bg-black/40 px-3 font-mono text-[11px] text-white outline-none transition placeholder:text-white/25 focus:border-indigo-400/50"
            />
          </label>
        </div>
        <p className="mb-4 text-[10.5px] leading-relaxed text-white/30">
          Déjalos vacíos para un catálogo público o local. Se guardan en el Administrador de credenciales de
          Windows y solo se envían como cabeceras desde Rust.
        </p>

        {catalogs.length === 0 ? (
          <p className="rounded-xl border border-dashed border-white/10 bg-white/[0.02] px-4 py-5 text-center text-[11.5px] text-white/40">
            Sin orígenes propios: ahora mismo solo se usa el catálogo de ejemplo de la app.
          </p>
        ) : (
          <div className="flex flex-col gap-1.5">
            {catalogs.map((profile) => (
              <div
                key={profile.id}
                className="rounded-xl border border-white/[0.07] bg-white/[0.02]"
              >
                <div className="flex flex-wrap items-center gap-3 px-3 py-2.5">
                  <Toggle
                    label={`Activar ${profile.label || profile.url}`}
                    checked={profile.enabled}
                    onChange={(value) =>
                      void persist(
                        catalogs.map((entry) =>
                          entry.id === profile.id ? { ...entry, enabled: value } : entry,
                        ),
                      )
                    }
                  />
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-[12px] text-white/80">
                      {profile.label || profile.id}
                    </p>
                    <p className="truncate font-mono text-[10px] text-white/30">{profile.url}</p>
                  </div>
                  {hasCredentials(auth[profile.id]) && <StatusPill tone="ok">Token</StatusPill>}
                  <GhostButton
                    onClick={() => setEditing(editing === profile.id ? null : profile.id)}
                  >
                    Credenciales
                  </GhostButton>
                  <GhostButton
                    tone="danger"
                    onClick={() => void persist(catalogs.filter((entry) => entry.id !== profile.id))}
                  >
                    <span className="flex items-center gap-1">
                      <TrashIcon className="h-3 w-3" />
                      Quitar
                    </span>
                  </GhostButton>
                </div>
                {editing === profile.id && (
                  <CatalogAuthEditor
                    profile={profile}
                    status={auth[profile.id]}
                    onSaved={(status) => {
                      setAuth((previous) => ({ ...previous, [profile.id]: status }));
                      void applyCatalogs(catalogs);
                    }}
                    onClose={() => setEditing(null)}
                  />
                )}
              </div>
            ))}
          </div>
        )}

        <div className="mt-3 flex items-center justify-between gap-3 border-t border-white/[0.06] pt-3">
          <p className="min-w-0 truncate text-[10.5px] text-white/30">
            {catalogStatus ?? (loaded ? `Activo: ${loaded}` : "Sin catálogos cargados")}
          </p>
          <GhostButton onClick={() => void applyCatalogs(catalogs)}>
            <span className="flex items-center gap-1">
              <RefreshIcon className="h-3 w-3" />
              Recargar
            </span>
          </GhostButton>
        </div>
      </Card>

      <Card className="mt-4">
        <h3 className="mb-1 text-sm font-semibold text-white/90">Nebula (catálogo NBX)</h3>
        <p className="mb-4 text-[11px] leading-relaxed text-white/40">
          Igual que el addon de Kodi: sincroniza el manifiesto cifrado a SQLite y expone fuentes
          <span className="font-mono text-white/55"> nebula://</span>. Al reproducir se resuelven contra el servidor y luego
          AllDebrid desbloquea el hoster. Necesitas Python 3 con <span className="font-mono">requests</span>.
        </p>

        <label className="mb-3 flex items-center gap-2 text-[11px] text-white/70">
          <input
            type="checkbox"
            checked={nebula.enabled}
            onChange={(event) =>
              void patch({
                nebula: { ...defaultSettings.nebula, ...nebula, enabled: event.target.checked },
              })
            }
            className="rounded border-white/20 bg-black/40"
          />
          Activar catálogo Nebula
        </label>

        <div className="mb-3 flex flex-wrap items-end gap-2">
          <label className="min-w-[16rem] flex-1">
            <span className="mb-1 block text-[10px] font-semibold uppercase tracking-[0.14em] text-white/35">
              Ruta a sync.json
            </span>
            <input
              value={nebula.syncJsonPath}
              onChange={(event) =>
                void patch({
                  nebula: { ...defaultSettings.nebula, ...nebula, syncJsonPath: event.target.value },
                })
              }
              placeholder="C:\…\plugin.video.nebula\resources\sync.json"
              spellCheck={false}
              className="h-9 w-full rounded-xl border border-white/10 bg-black/40 px-3 font-mono text-[11px] text-white outline-none transition placeholder:text-white/25 focus:border-indigo-400/50"
            />
          </label>
          <label className="min-w-[12rem] flex-1">
            <span className="mb-1 block text-[10px] font-semibold uppercase tracking-[0.14em] text-white/35">
              Resolver (opcional)
            </span>
            <input
              value={nebula.resolverUrl}
              onChange={(event) =>
                void patch({
                  nebula: { ...defaultSettings.nebula, ...nebula, resolverUrl: event.target.value },
                })
              }
              placeholder="https://nebula.dns.army"
              spellCheck={false}
              className="h-9 w-full rounded-xl border border-white/10 bg-black/40 px-3 font-mono text-[11px] text-white outline-none transition placeholder:text-white/25 focus:border-indigo-400/50"
            />
          </label>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3 border-t border-white/[0.06] pt-3">
          <p className="min-w-0 truncate text-[10.5px] text-white/30">
            {nebulaStatus ??
              (nebula.enabled
                ? nebula.syncJsonPath.trim()
                  ? "Pulsa sincronizar para descargar el catálogo."
                  : "Activo: indica la ruta completa a sync.json y sincroniza."
                : "Desactivado")}
          </p>
          <div className="flex flex-wrap gap-2">
            <GhostButton
              disabled={!nebula.enabled || !nebula.syncJsonPath.trim() || !tauriAvailable()}
              onClick={() => void syncNebulaCatalog(false)}
            >
              <span className="flex items-center gap-1">
                <RefreshIcon className="h-3 w-3" />
                Sincronizar Nebula
              </span>
            </GhostButton>
            <GhostButton
              disabled={!nebula.enabled || !nebula.syncJsonPath.trim() || !tauriAvailable()}
              onClick={() => void syncNebulaCatalog(true)}
            >
              Solo reexportar
            </GhostButton>
          </div>
        </div>
      </Card>

      <FolderImportCard />
    </section>
  );
}

/**
 * Importación de una carpeta compartida de 1Fichier (`/dir/…`) o MediaFire
 * (`/folder/…`).
 *
 * Rust obtiene los archivos (HTML en 1Fichier, API JSON en MediaFire), los
 * agrupa por temporada y aquí se guardan como fuentes del catálogo local
 * (localStorage), enlazadas al TMDB ID de la serie para que la ficha muestre
 * miniaturas y sinopsis de cada capítulo.
 *
 * Si la carpeta raíz solo tiene subcarpetas (una por temporada en MediaFire),
 * se listan para que el usuario elija cuál importar con el mismo TMDB ID.
 */
function FolderImportCard() {
  const imports = useCatalogStore((state) => state.imports);
  const importFolder = useCatalogStore((state) => state.importFolder);
  const removeImport = useCatalogStore((state) => state.removeImport);
  const secrets = useSettingsStore((state) => state.secrets);
  const services = useSettingsStore((state) => state.settings.services);

  // Los hosters no dan enlaces directos sin cuenta: sin Debrid no hay reproducción.
  const debridReady = DEBRID_PROVIDERS.some(
    (provider) => secrets[provider.id].configured && (services[provider.id]?.enabled ?? true),
  );

  const [url, setUrl] = useState("");
  const [tmdbId, setTmdbId] = useState("");
  const [title, setTitle] = useState("");
  const [kind, setKind] = useState<ImportKind>("series");
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<CatalogItem[]>([]);
  const [subfolders, setSubfolders] = useState<ImportedSubfolder[]>([]);
  const [searching, setSearching] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const search = async () => {
    const term = query.trim();
    if (!term) return;
    setSearching(true);
    setError(null);
    try {
      const found = await searchTitles(term);
      const wanted = kind === "movies" ? "movie" : "tv";
      const matches = found.filter((item) => item.kind === wanted).slice(0, 6);
      setResults(matches);
      if (matches.length === 0) {
        setError(
          kind === "movies"
            ? "TMDB no devolvió películas con ese nombre."
            : "TMDB no devolvió series con ese nombre.",
        );
      }
    } catch (err) {
      setError(errorMessage(err, "no pude buscar en TMDB"));
    } finally {
      setSearching(false);
    }
  };

  const run = async (source?: string) => {
    const target = (source ?? url).trim();
    const id = Number(tmdbId);
    if (!target) {
      setError("pega la URL de la carpeta (1fichier.com/dir/… o mediafire.com/folder/…)");
      return;
    }
    if (!Number.isFinite(id) || id <= 0) {
      setError(`indica el TMDB ID de la ${kind === "movies" ? "película" : "serie"}`);
      return;
    }
    setBusy(true);
    setError(null);
    const result = await importFolder({ url: target, tmdbId: id, title, kind });
    setBusy(false);
    setSubfolders(result.subfolders);
    if (result.error) {
      setError(result.error);
      return;
    }
    // Raíz con subcarpetas: se mantiene el formulario para elegir cuál.
    if (result.subfolders.length > 0) return;
    setUrl("");
    setTmdbId("");
    setTitle("");
    setQuery("");
    setResults([]);
  };

  const runSubfolder = (subfolder: ImportedSubfolder) => {
    setUrl(subfolder.url);
    void run(subfolder.url);
  };

  const input =
    "h-9 w-full rounded-xl border border-white/10 bg-black/40 px-3 text-[11.5px] text-white outline-none transition placeholder:text-white/25 focus:border-indigo-400/50";

  return (
    <Card>
      <div className="mb-3 flex items-start justify-between gap-3">
        <div>
          <h3 className="text-[12px] font-semibold text-white/85">
            Importar carpeta (1Fichier · MediaFire)
          </h3>
          <p className="mt-0.5 text-[10.5px] leading-relaxed text-white/35">
            Pega una carpeta compartida (<span className="font-mono">/dir/…</span> de 1Fichier o{" "}
            <span className="font-mono">/folder/…</span> de MediaFire). En modo serie se agrupan los
            episodios por temporada; en modo película cada vídeo es una fuente y{" "}
            <strong className="font-semibold text-white/55">no hace falta numeración</strong>. Al
            reproducir se desbloquea con el proveedor Debrid conectado.
          </p>
        </div>
        <StatusPill tone={imports.length > 0 ? "ok" : "muted"}>
          {imports.length} {imports.length === 1 ? "título" : "títulos"}
        </StatusPill>
      </div>

      <div className="mb-2 flex flex-wrap items-center gap-2">
        <span className="text-[10px] font-semibold uppercase tracking-[0.14em] text-white/35">
          Importar como
        </span>
        <div className="flex rounded-lg border border-white/10 bg-black/30 p-0.5">
          {(
            [
              { id: "series", label: "Serie" },
              { id: "movies", label: "Película" },
            ] as const
          ).map((option) => (
            <button
              key={option.id}
              type="button"
              onClick={() => {
                setKind(option.id);
                setResults([]);
                setError(null);
              }}
              className={`rounded-md px-2.5 py-1 text-[10.5px] transition ${
                kind === option.id
                  ? "bg-indigo-500/25 text-indigo-100"
                  : "text-white/45 hover:text-white/75"
              }`}
            >
              {option.label}
            </button>
          ))}
        </div>
        <span className="text-[10px] text-white/25">
          {kind === "movies"
            ? "Cada vídeo es una fuente; se ignoran carpetas y extras."
            : "Requiere numeración de episodio (S01E01, 1x01, 01-…)."}
        </span>
      </div>

      {!debridReady && (
        <p className="mb-2 flex items-start gap-2 rounded-xl border border-amber-400/25 bg-amber-500/10 px-3 py-2 text-[10.5px] leading-relaxed text-amber-100/90">
          <AlertIcon className="mt-0.5 h-3 w-3 shrink-0" />
          Sin proveedor Debrid conectado: los episodios se importan igual, pero los hosters no
          entregan enlaces directos sin cuenta y el reproductor se quedará en 0:00. Conecta AllDebrid,
          Real-Debrid o TorBox en Servicios.
        </p>
      )}

      <div className="grid gap-2 sm:grid-cols-[minmax(0,1fr)_7rem]">
        <label>
          <span className="mb-1 block text-[10px] font-semibold uppercase tracking-[0.14em] text-white/35">
            URL de la carpeta
          </span>
          <input
            value={url}
            onChange={(event) => {
              setUrl(event.target.value);
              // Otra carpeta: las subcarpetas que había ya no sirven.
              setSubfolders([]);
            }}
            placeholder="https://1fichier.com/dir/… o mediafire.com/folder/…"
            spellCheck={false}
            className={`${input} font-mono text-[11px]`}
          />
        </label>
        <label>
          <span className="mb-1 block text-[10px] font-semibold uppercase tracking-[0.14em] text-white/35">
            TMDB ID
          </span>
          <input
            value={tmdbId}
            onChange={(event) => setTmdbId(event.target.value.replace(/[^0-9]/g, ""))}
            placeholder={kind === "movies" ? "27205" : "1399"}
            inputMode="numeric"
            className={`${input} font-mono`}
          />
        </label>
      </div>

      <div className="mt-2 grid gap-2 sm:grid-cols-[minmax(0,1fr)_minmax(0,1fr)_auto]">
        <label>
          <span className="mb-1 block text-[10px] font-semibold uppercase tracking-[0.14em] text-white/35">
            {kind === "movies" ? "Nombre de la película" : "Nombre de la serie"}
          </span>
          <input
            value={title}
            onChange={(event) => setTitle(event.target.value)}
            placeholder="Opcional: se usa en el catálogo"
            className={input}
          />
        </label>
        <label>
          <span className="mb-1 block text-[10px] font-semibold uppercase tracking-[0.14em] text-white/35">
            Buscar por nombre
          </span>
          <input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") void search();
            }}
            placeholder={
              !isTmdbConfigured()
                ? "Configura TMDB en Servicios"
                : kind === "movies"
                  ? "El Señor de los Anillos…"
                  : "Juego de Tronos…"
            }
            disabled={!isTmdbConfigured()}
            className={input}
          />
        </label>
        <div className="flex items-end gap-2">
          <GhostButton onClick={() => void search()} disabled={!isTmdbConfigured() || searching}>
            {searching ? "Buscando…" : "Buscar"}
          </GhostButton>
          <GhostButton tone="primary" onClick={() => void run()} disabled={busy}>
            {busy ? "Importando…" : "Importar"}
          </GhostButton>
        </div>
      </div>

      {results.length > 0 && (
        <div className="mt-2 flex flex-wrap gap-1.5">
          {results.map((item) => (
            <button
              key={item.key}
              type="button"
              onClick={() => {
                setTmdbId(String(item.tmdbId));
                setTitle(item.title);
                setResults([]);
                setError(null);
              }}
              className="flex items-center gap-2 rounded-lg border border-white/10 bg-white/[0.04] py-1 pl-1 pr-2.5 text-left transition hover:border-indigo-400/40 hover:bg-indigo-500/10"
            >
              <span className="h-9 w-6 shrink-0 overflow-hidden rounded bg-white/5">
                {item.poster ? (
                  <img src={item.poster} alt="" className="h-full w-full object-cover" />
                ) : null}
              </span>
              <span className="min-w-0">
                <span className="block max-w-[13rem] truncate text-[11px] text-white/80">{item.title}</span>
                <span className="block font-mono text-[9px] text-white/30">
                  {item.year || "—"} · id {item.tmdbId}
                </span>
              </span>
            </button>
          ))}
        </div>
      )}

      {subfolders.length > 0 && (
        <div className="mt-2 rounded-xl border border-white/[0.07] bg-white/[0.02] p-2">
          <p className="mb-1.5 px-1 text-[10px] font-semibold uppercase tracking-[0.14em] text-white/35">
            Subcarpetas de la raíz · elige cuál importar
          </p>
          <div className="flex flex-wrap gap-1.5">
            {subfolders.map((folder) => (
              <button
                key={folder.folderKey}
                type="button"
                disabled={busy}
                onClick={() => runSubfolder(folder)}
                className="flex items-center gap-2 rounded-lg border border-white/10 bg-white/[0.04] px-2.5 py-1.5 text-left transition hover:border-indigo-400/40 hover:bg-indigo-500/10 disabled:opacity-40"
              >
                <span className="min-w-0">
                  <span className="block max-w-[15rem] truncate text-[11px] text-white/80">
                    {folder.name}
                  </span>
                  <span className="block font-mono text-[9px] text-white/30">
                    {folder.fileCount} {folder.fileCount === 1 ? "archivo" : "archivos"}
                  </span>
                </span>
              </button>
            ))}
          </div>
        </div>
      )}

      {error && (
        <p className="mt-2 flex items-start gap-1.5 rounded-lg border border-red-400/20 bg-red-500/10 px-2.5 py-1.5 text-[10.5px] leading-relaxed text-red-200/90">
          <AlertIcon className="mt-px h-3 w-3 shrink-0" />
          {error}
        </p>
      )}

      {imports.length > 0 && (
        <div className="mt-3 flex flex-col gap-1.5 border-t border-white/[0.06] pt-3">
          {imports.map((entry) => {
            const seasons = new Set(
              entry.sources.filter((source) => source.season).map((source) => source.season),
            ).size;
            const detail =
              entry.mediaType === "movie"
                ? `${entry.sources.length} ${entry.sources.length === 1 ? "fuente" : "fuentes"} · película`
                : `${entry.sources.length} episodios · ${
                    seasons === 1 ? "1 temporada" : `${seasons} temporadas`
                  } · serie`;
            return (
              <div
                key={entry.tmdbId}
                className="flex items-center gap-3 rounded-xl border border-white/[0.07] bg-white/[0.02] px-3 py-2"
              >
                <div className="min-w-0 flex-1">
                  <p className="truncate text-[11.5px] text-white/80">{entry.title}</p>
                  <p className="truncate font-mono text-[9.5px] text-white/30">
                    TMDB {entry.tmdbId} · {detail}
                  </p>
                </div>
                <GhostButton tone="danger" onClick={() => removeImport(entry.tmdbId)}>
                  <span className="flex items-center gap-1">
                    <TrashIcon className="h-3 w-3" />
                    Quitar
                  </span>
                </GhostButton>
              </div>
            );
          })}
        </div>
      )}
    </Card>
  );
}

/**
 * Editor de credenciales de un catálogo privado.
 *
 * Nunca se muestra el valor guardado: solo su máscara. Se puede sustituir una
 * credencial sin tocar la otra, o borrar ambas de golpe.
 */
function CatalogAuthEditor({
  profile,
  status,
  onSaved,
  onClose,
}: {
  profile: CatalogProfile;
  status: CatalogAuthStatus | undefined;
  onSaved: (status: CatalogAuthStatus) => void;
  onClose: () => void;
}) {
  const [apikey, setApikey] = useState("");
  const [token, setToken] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const save = async (clear = false) => {
    setBusy(true);
    setError(null);
    try {
      // Solo se envían las que el usuario ha escrito: `undefined` no toca nada.
      const next = await setCatalogAuth(profile.id, {
        apikey: clear ? "" : apikey.trim() || undefined,
        token: clear ? "" : token.trim() || undefined,
      });
      setApikey("");
      setToken("");
      onSaved(next);
      if (clear) onClose();
    } catch (err) {
      setError(errorMessage(err, "no pude guardar las credenciales"));
    } finally {
      setBusy(false);
    }
  };

  const field = (
    label: string,
    value: string,
    onChange: (value: string) => void,
    placeholder: string,
    saved: string | null | undefined,
  ) => (
    <label className="min-w-0 flex-1">
      <span className="mb-1 block text-[10px] font-semibold uppercase tracking-[0.14em] text-white/35">
        {label}
      </span>
      <input
        type="password"
        value={value}
        onChange={(event) => onChange(event.target.value)}
        placeholder={saved ? `Guardado: ${saved}` : placeholder}
        autoComplete="off"
        spellCheck={false}
        className="h-9 w-full rounded-xl border border-white/10 bg-black/40 px-3 font-mono text-[11px] text-white outline-none transition placeholder:text-white/25 focus:border-indigo-400/50"
      />
    </label>
  );

  return (
    <div className="border-t border-white/[0.06] px-3 py-3">
      <div className="flex flex-wrap items-end gap-2">
        {field(
          "API key",
          apikey,
          setApikey,
          "anon key de Supabase",
          status?.apikey.masked,
        )}
        {field("Token", token, setToken, "JWT del catálogo", status?.token.masked)}
        <GhostButton
          tone="primary"
          onClick={() => void save(false)}
          disabled={busy || (!apikey.trim() && !token.trim())}
        >
          {busy ? "Guardando…" : "Guardar"}
        </GhostButton>
        <GhostButton onClick={onClose} disabled={busy}>
          Cerrar
        </GhostButton>
        {hasCredentials(status) && (
          <GhostButton tone="danger" onClick={() => void save(true)} disabled={busy}>
            Borrar
          </GhostButton>
        )}
      </div>
      <p className="mt-2 text-[10.5px] leading-relaxed text-white/30">
        {profile.url.includes("supabase")
          ? "Supabase: la API key es la anon key del proyecto y el token es el JWT con el claim del catálogo (Authorization: Bearer)."
          : "Solo para catálogos que exigen cabeceras de autenticación. Los públicos pueden dejarse vacíos."}
      </p>
      {error && (
        <p className="mt-2 flex items-start gap-2 rounded-lg border border-red-400/20 bg-red-950/40 px-3 py-2 text-[11px] text-red-200">
          <AlertIcon className="mt-px h-3.5 w-3.5 shrink-0" />
          {error}
        </p>
      )}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Datos
// ---------------------------------------------------------------------------

export function DataSection() {
  const continueList = useCatalogStore((state) => state.continueList);
  const watchlist = useCatalogStore((state) => state.watchlist);
  const catalogUrl = useCatalogStore((state) => state.catalogUrl);
  const clearContinue = useCatalogStore((state) => state.clearContinue);
  const clearWatchlist = useCatalogStore((state) => state.clearWatchlist);
  const resetCatalog = useCatalogStore((state) => state.resetCatalog);
  const resetAll = useSettingsStore((state) => state.resetAll);

  const confirmAnd = (question: string, action: () => void) => {
    if (window.confirm(question)) action();
  };

  return (
    <section>
      <SectionHeader
        title="Datos"
        description="Lo que la app guarda en este PC: progreso, lista personal y catálogos cargados. Tus cuentas no se tocan aquí."
      />

      <Card>
        <div className="-my-1">
          <SettingRow
            title="Continuar viendo"
            description={`${continueList.length} título${continueList.length === 1 ? "" : "s"} con progreso guardado.`}
          >
            <GhostButton
              onClick={() =>
                confirmAnd("¿Borrar todo el progreso de «Continuar viendo»?", clearContinue)
              }
              disabled={continueList.length === 0}
            >
              <span className="flex items-center gap-1">
                <TrashIcon className="h-3 w-3" />
                Borrar
              </span>
            </GhostButton>
          </SettingRow>

          <SettingRow
            title="Mi Lista"
            description={`${watchlist.length} título${watchlist.length === 1 ? "" : "s"} guardado${watchlist.length === 1 ? "" : "s"}.`}
          >
            <GhostButton
              onClick={() => confirmAnd("¿Vaciar tu lista personal?", clearWatchlist)}
              disabled={watchlist.length === 0}
            >
              <span className="flex items-center gap-1">
                <TrashIcon className="h-3 w-3" />
                Vaciar
              </span>
            </GhostButton>
          </SettingRow>

          <SettingRow
            title="Fuentes del catálogo"
            description="Vuelve al catálogo de ejemplo y descarta los JSON cargados en esta sesión."
            last
          >
            <GhostButton onClick={() => void resetCatalog()} disabled={!catalogUrl}>
              <span className="flex items-center gap-1">
                <DatabaseIcon className="h-3 w-3" />
                Restablecer
              </span>
            </GhostButton>
          </SettingRow>
        </div>
      </Card>

      <Card className="mt-4 border-red-400/15 bg-red-500/[0.04]">
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div className="flex min-w-0 items-start gap-2.5">
            <AlertIcon className="mt-0.5 h-4 w-4 shrink-0 text-red-300/80" />
            <div>
              <p className="text-[12.5px] font-medium text-white/85">Restablecer todo</p>
              <p className="mt-0.5 text-[11px] leading-relaxed text-white/40">
                Borra ajustes, catálogos y las cuentas conectadas de este PC. Esta acción no se puede deshacer.
              </p>
            </div>
          </div>
          <GhostButton
            tone="danger"
            onClick={() =>
              confirmAnd(
                "Se borrarán los ajustes y las cuentas conectadas en este PC. ¿Continuar?",
                () => void resetAll(),
              )
            }
          >
            Restablecer ajustes
          </GhostButton>
        </div>
      </Card>
    </section>
  );
}

// ---------------------------------------------------------------------------
// Acerca de
// ---------------------------------------------------------------------------

export function AboutSection() {
  const settingsPath = useSettingsStore((state) => state.settingsPath);
  const secrets = useSettingsStore((state) => state.secrets);
  const restartOnboarding = useSettingsStore((state) => state.restartOnboarding);

  const devKey = Object.values(secrets).some((status) => status.source === "env");

  return (
    <section>
      <SectionHeader
        title="Acerca de"
        description="Nebula: reproductor 4K HDR con libmpv, catálogo TMDB y resolución de magnets vía AllDebrid, Real-Debrid o TorBox."
      />

      <Card>
        <div className="-my-1">
          <SettingRow title="Versión" description="Reproductor + OSD + catálogo propio">
            <span className="font-mono text-[11.5px] text-white/50">0.1.0</span>
          </SettingRow>
          <SettingRow title="Archivo de ajustes" description="Preferencias de este usuario de Windows." last={!devKey}>
            <span className="max-w-[22rem] truncate font-mono text-[10.5px] text-white/40" title={settingsPath ?? ""}>
              {settingsPath ?? "no disponible"}
            </span>
          </SettingRow>
          {devKey && (
            <SettingRow
              last
              title="Claves desde .env"
              description="Estás en una build de desarrollo: alguna clave viene del .env. En la versión distribuida el .env se ignora."
            >
              <StatusPill tone="warn">Desarrollo</StatusPill>
            </SettingRow>
          )}
        </div>
      </Card>

      <Card className="mt-4">
        <p className="text-[11.5px] leading-relaxed text-white/45">
          <BoltIcon className="mr-1 inline h-3 w-3 text-indigo-300" />
          Tu progreso, tu lista y tus claves se quedan en este equipo. Al instalar la app en otro PC, ese equipo empieza
          sin cuentas ni datos: no hay sincronización ni nube.
        </p>
        <div className="mt-3">
          <GhostButton onClick={() => void restartOnboarding()}>Ver introducción</GhostButton>
        </div>
      </Card>
    </section>
  );
}

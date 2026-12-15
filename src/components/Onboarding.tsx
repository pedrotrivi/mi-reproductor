import { useState, type ReactNode } from "react";
import { useCatalogStore } from "../store/catalogStore";
import {
  DEBRID_PROVIDERS,
  TMDB_SECRET,
  useSettingsStore,
  type DebridProviderId,
} from "../store/settingsStore";
import { PlayIcon, SettingsIcon, ShieldIcon } from "./Icons";
import { BrandLogo, BrandWordmark } from "./Brand";
import { GhostButton, SecretField } from "./settings/SettingsControls";
import { WindowControls } from "./TitleBar";

const STEPS = ["Bienvenida", "Servicios", "Catálogo"] as const;

export function Onboarding() {
  const loaded = useSettingsStore((state) => state.loaded);
  const settings = useSettingsStore((state) => state.settings);
  const patch = useSettingsStore((state) => state.patch);
  const finishOnboarding = useSettingsStore((state) => state.finishOnboarding);
  const applyCatalogs = useCatalogStore((state) => state.applyCatalogs);

  const [step, setStep] = useState(0);
  const [url, setUrl] = useState("");
  const [busy, setBusy] = useState(false);
  const [provider, setProvider] = useState<DebridProviderId>(
    settings.services.debrid.active ?? "alldebrid",
  );

  if (!loaded || !settings.firstRun) return null;

  const meta = DEBRID_PROVIDERS.find((entry) => entry.id === provider) ?? DEBRID_PROVIDERS[0];

  const finish = async () => {
    setBusy(true);
    const clean = url.trim();
    if (clean && !settings.catalogs.some((profile) => profile.url === clean)) {
      const next = [
        ...settings.catalogs,
        {
          id: clean.replace(/[^a-zA-Z0-9]/g, "").slice(-20).toLowerCase() || "catalogo",
          url: clean,
          label: "",
          enabled: true,
        },
      ];
      await patch({ catalogs: next });
      await applyCatalogs(next);
    }
    await finishOnboarding();
    setBusy(false);
  };

  return (
    <div className="fixed inset-0 z-[70] flex flex-col bg-[#09090f]">
      <div
        data-tauri-drag-region
        className="flex h-12 shrink-0 items-stretch justify-end"
      >
        <div data-tauri-drag-region className="flex-1" />
        <WindowControls className="h-12" />
      </div>

      <div className="flex min-h-0 flex-1 items-center justify-center px-6 pb-10">
        <div className="w-[min(46rem,100%)] overflow-hidden rounded-2xl border border-white/10 bg-[#0b0b13] shadow-[0_40px_120px_rgba(0,0,0,0.8)]">
          <div className="border-b border-white/5 bg-[radial-gradient(circle_at_20%_0%,rgba(99,102,241,0.22),transparent_60%)] px-8 py-6">
            <div className="flex items-center gap-2.5">
              <BrandLogo />
              <BrandWordmark />
            </div>
          </div>

          <div className="px-8 py-7">
            {step === 0 && (
              <div>
                <h1 className="text-[22px] font-bold tracking-tight text-white">
                  Tu cine en casa, sin cuentas obligatorias
                </h1>
                <p className="mt-2 max-w-[36rem] text-[12.5px] leading-relaxed text-white/50">
                  TRVideos es un reproductor 4K HDR con libmpv, catálogo de TMDB y resolución de magnets. Puedes
                  empezar sin conectar nada y hacerlo luego desde Ajustes.
                </p>
                <div className="mt-5 space-y-2.5">
                  <Bullet icon={<ShieldIcon className="h-4 w-4 text-emerald-300/80" />}>
                    Tus claves se guardan en <strong className="font-medium text-white/75">este PC</strong>, con tu
                    usuario de Windows. No viajan en el instalador ni a otros equipos.
                  </Bullet>
                  <Bullet icon={<SettingsIcon className="h-4 w-4 text-indigo-300/80" />}>
                    Todo lo conectas después desde <strong className="font-medium text-white/75">Ajustes</strong>{" "}
                    (Ctrl + coma), cuando quieras.
                  </Bullet>
                  <Bullet icon={<PlayIcon className="h-4 w-4 text-violet-300/80" />}>
                    También puedes abrir archivos locales y URLs directas sin ninguna cuenta.
                  </Bullet>
                </div>
              </div>
            )}

            {step === 1 && (
              <div>
                <h1 className="text-[19px] font-bold tracking-tight text-white">Conecta tus servicios (opcional)</h1>
                <p className="mt-1.5 text-[12px] leading-relaxed text-white/45">
                  Solo se guardan en este equipo. Puedes saltarte este paso y hacerlo más tarde.
                </p>
                <div className="mt-5 space-y-5">
                  <div>
                    <p className="mb-2 text-[11px] font-semibold uppercase tracking-[0.14em] text-white/40">
                      Servicio debrid · magnets
                    </p>
                    <div className="mb-3 grid grid-cols-3 gap-2">
                      {DEBRID_PROVIDERS.map((entry) => (
                        <button
                          key={entry.id}
                          type="button"
                          onClick={() => {
                            setProvider(entry.id);
                            void patch({
                              services: { ...settings.services, debrid: { active: entry.id } },
                            });
                          }}
                          className={`rounded-xl border px-2 py-2 text-[11px] font-medium transition ${
                            provider === entry.id
                              ? "border-indigo-400/40 bg-gradient-to-br from-indigo-500/20 to-purple-500/10 text-white"
                              : "border-white/10 bg-white/[0.03] text-white/55 hover:bg-white/[0.06] hover:text-white/80"
                          }`}
                        >
                          {entry.name}
                        </button>
                      ))}
                    </div>
                    <SecretField
                      key={provider}
                      id={provider}
                      placeholder={meta.placeholder}
                      hint={meta.hint}
                      docsLabel="Consíguela en"
                      docsValue={meta.keySite}
                    />
                  </div>
                  <div>
                    <p className="mb-1.5 text-[11px] font-semibold uppercase tracking-[0.14em] text-white/40">
                      TMDB · carátulas y sinopsis
                    </p>
                    <SecretField
                      id={TMDB_SECRET}
                      placeholder="Token v4 (eyJ…) o API key v3"
                      docsLabel="Gratis en"
                      docsValue="themoviedb.org/settings/api"
                    />
                  </div>
                </div>
              </div>
            )}

            {step === 2 && (
              <div>
                <h1 className="text-[19px] font-bold tracking-tight text-white">¿Tienes un catálogo propio?</h1>
                <p className="mt-1.5 text-[12px] leading-relaxed text-white/45">
                  Un JSON con tus fuentes (<span className="font-mono text-white/60">tmdbId</span> +{" "}
                  <span className="font-mono text-white/60">sources</span>). Si no, empezamos con el catálogo de
                  ejemplo y lo añades desde Ajustes.
                </p>
                <input
                  value={url}
                  onChange={(event) => setUrl(event.target.value)}
                  placeholder="https://…/catalogo.json  ·  C:\ruta\catalogo.json"
                  spellCheck={false}
                  className="mt-5 h-10 w-full rounded-xl border border-white/10 bg-black/40 px-3 font-mono text-[11.5px] text-white outline-none transition placeholder:text-white/25 focus:border-indigo-400/50"
                />
                <p className="mt-2 text-[10.5px] text-white/30">
                  Puedes dejarlo vacío: la app arranca con datos de ejemplo y no falla si no hay fuentes. Si el
                  catálogo es privado (Supabase), añade su API key y token después en Ajustes → Catálogo.
                </p>
              </div>
            )}
          </div>

          <div className="flex items-center justify-between gap-4 border-t border-white/5 px-8 py-4">
            <div className="flex items-center gap-1.5">
              {STEPS.map((label, index) => (
                <span
                  key={label}
                  className={`h-1.5 rounded-full transition-all ${
                    index === step ? "w-6 bg-indigo-400" : "w-1.5 bg-white/15"
                  }`}
                />
              ))}
            </div>

            <div className="flex items-center gap-2">
              <GhostButton onClick={() => void finish()} disabled={busy}>
                Saltar
              </GhostButton>
              {step > 0 && (
                <GhostButton onClick={() => setStep((value) => value - 1)} disabled={busy}>
                  Atrás
                </GhostButton>
              )}
              {step < STEPS.length - 1 ? (
                <GhostButton tone="primary" onClick={() => setStep((value) => value + 1)}>
                  Siguiente
                </GhostButton>
              ) : (
                <button
                  type="button"
                  onClick={() => void finish()}
                  disabled={busy}
                  className="h-9 rounded-full bg-gradient-to-r from-indigo-500 to-purple-600 px-5 text-[12px] font-semibold text-white shadow-[0_8px_24px_rgba(99,102,241,0.35)] transition hover:brightness-110 disabled:opacity-40"
                >
                  {busy ? "Preparando…" : "Empezar"}
                </button>
              )}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}

function Bullet({ icon, children }: { icon: ReactNode; children: ReactNode }) {
  return (
    <div className="flex items-start gap-2.5 rounded-xl border border-white/[0.06] bg-white/[0.02] px-3.5 py-2.5">
      <span className="mt-0.5 shrink-0">{icon}</span>
      <p className="text-[11.5px] leading-relaxed text-white/50">{children}</p>
    </div>
  );
}

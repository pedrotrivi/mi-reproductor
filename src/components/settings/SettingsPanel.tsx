import { useEffect, type ReactElement } from "react";
import { SECRET_IDS, useSettingsStore, type SettingsSection } from "../../store/settingsStore";
import {
  AlertIcon,
  CheckIcon,
  DatabaseIcon,
  InfoIcon,
  KeyIcon,
  LayersIcon,
  PlayIcon,
  SettingsIcon,
  ShieldIcon,
} from "../Icons";
import { WindowControls } from "../TitleBar";
import { AboutSection, CatalogSection, DataSection, PlaybackSection, ServicesSection } from "./sections";

const NAV: Array<{ id: SettingsSection; label: string; icon: typeof KeyIcon }> = [
  { id: "services", label: "Servicios", icon: KeyIcon },
  { id: "playback", label: "Reproducción", icon: PlayIcon },
  { id: "catalog", label: "Catálogo", icon: LayersIcon },
  { id: "data", label: "Datos", icon: DatabaseIcon },
  { id: "about", label: "Acerca de", icon: InfoIcon },
];

const SECTIONS: Record<SettingsSection, () => ReactElement> = {
  services: ServicesSection,
  playback: PlaybackSection,
  catalog: CatalogSection,
  data: DataSection,
  about: AboutSection,
};

export function SettingsPanel() {
  const open = useSettingsStore((state) => state.open);
  const section = useSettingsStore((state) => state.section);
  const setOpen = useSettingsStore((state) => state.setOpen);
  const setSection = useSettingsStore((state) => state.setSection);
  const error = useSettingsStore((state) => state.error);
  const notice = useSettingsStore((state) => state.notice);
  const setNotice = useSettingsStore((state) => state.setNotice);
  const secrets = useSettingsStore((state) => state.secrets);

  useEffect(() => {
    if (!open) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        setOpen(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, setOpen]);

  useEffect(() => {
    if (!notice) return;
    const timer = window.setTimeout(() => setNotice(null), 4200);
    return () => window.clearTimeout(timer);
  }, [notice, setNotice]);

  if (!open) return null;

  const Section = SECTIONS[section];
  const connected = Object.values(secrets).filter((status) => status.configured).length;

  return (
    <div className="fixed inset-0 z-[60] flex flex-col bg-[#09090f]">
      {/* Cabecera arrastrable: la ventana no tiene decoraciones nativas. */}
      <header
        data-tauri-drag-region
        className="flex h-16 shrink-0 items-center gap-3 border-b border-white/5 bg-[#09090f]/95 pl-6 backdrop-blur-xl"
      >
        <div className="grid h-9 w-9 place-items-center rounded-xl border border-white/10 bg-white/[0.04] text-indigo-200">
          <SettingsIcon className="h-4 w-4" />
        </div>
        <div className="leading-tight" data-tauri-drag-region>
          <p className="text-[13px] font-semibold tracking-tight text-white">Ajustes</p>
          <p className="text-[9.5px] uppercase tracking-[0.18em] text-white/30">
            Solo en este PC · {connected}/{SECRET_IDS.length} conectados
          </p>
        </div>

        <button
          type="button"
          onClick={() => setOpen(false)}
          className="pointer-events-auto ml-auto flex h-9 items-center gap-1.5 rounded-full border border-white/10 bg-white/[0.05] px-3.5 text-[11.5px] font-medium text-white/75 transition hover:border-indigo-400/40 hover:bg-indigo-500/15 hover:text-white"
        >
          Volver
          <span className="rounded border border-white/10 px-1 font-mono text-[9px] text-white/35">Esc</span>
        </button>

        <div className="h-6 w-px shrink-0 bg-white/10" />
        <WindowControls className="h-16 shrink-0" />
      </header>

      <div className="flex min-h-0 flex-1">
        {/* Navegación lateral */}
        <nav className="flex w-56 shrink-0 flex-col gap-1 border-r border-white/5 bg-white/[0.012] px-3 py-5">
          {NAV.map((item) => {
            const active = section === item.id;
            const Icon = item.icon;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => setSection(item.id)}
                aria-current={active ? "page" : undefined}
                className={`flex h-9 items-center gap-2.5 rounded-lg px-3 text-[12px] font-medium transition ${
                  active
                    ? "bg-gradient-to-r from-indigo-500/20 to-purple-500/10 text-white shadow-[inset_0_0_0_1px_rgba(129,140,248,0.25)]"
                    : "text-white/45 hover:bg-white/5 hover:text-white/80"
                }`}
              >
                <Icon className={`h-3.5 w-3.5 ${active ? "text-indigo-300" : "text-white/35"}`} />
                {item.label}
              </button>
            );
          })}

          <div className="mt-auto rounded-xl border border-white/[0.07] bg-white/[0.02] p-3">
            <p className="flex items-center gap-1.5 text-[10px] font-semibold uppercase tracking-[0.12em] text-white/35">
              <ShieldIcon className="h-3 w-3 text-emerald-300/70" />
              Privado
            </p>
            <p className="mt-1.5 text-[10.5px] leading-relaxed text-white/30">
              Las claves se guardan con tu usuario de Windows. No viajan en el instalador ni a otros equipos.
            </p>
          </div>
        </nav>

        {/* Contenido */}
        <div className="no-scrollbar min-w-0 flex-1 overflow-y-auto px-8 py-7">
          <div className="mx-auto w-full max-w-[56rem]">
            {(error || notice) && (
              <div
                className={`mb-5 flex items-start gap-2 rounded-xl border px-3.5 py-2.5 text-[11.5px] ${
                  error
                    ? "border-red-400/25 bg-red-950/40 text-red-200"
                    : "border-emerald-400/20 bg-emerald-500/[0.07] text-emerald-200"
                }`}
              >
                {error ? (
                  <AlertIcon className="mt-px h-3.5 w-3.5 shrink-0" />
                ) : (
                  <CheckIcon className="mt-px h-3.5 w-3.5 shrink-0" />
                )}
                {error ?? notice}
              </div>
            )}

            <Section />
          </div>
        </div>
      </div>
    </div>
  );
}

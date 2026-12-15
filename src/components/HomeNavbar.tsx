import { useEffect } from "react";
import { BrandLogo, BrandWordmark } from "./Brand";
import { useCatalogStore, type HomeTab } from "../store/catalogStore";
import { openSettings } from "../store/settingsStore";
import { usePlayerStore } from "../store/playerStore";
import { useDebridCloudStore } from "../store/debridCloudStore";
import { CloudDownloadIcon, LinkIcon, SettingsIcon } from "./Icons";
import { SearchSuggest } from "./SearchSuggest";
import { WindowControls } from "./TitleBar";

const TABS: Array<{ id: HomeTab; label: string }> = [
  { id: "home", label: "Inicio" },
  { id: "movies", label: "Películas" },
  { id: "series", label: "Series" },
  { id: "collections", label: "Colecciones" },
  { id: "watchlist", label: "Mi Lista" },
];

export function HomeNavbar() {
  const tab = useCatalogStore((state) => state.tab);
  const setTab = useCatalogStore((state) => state.setTab);
  const setInputOpen = usePlayerStore((state) => state.setInputOpen);

  const openCloud = useDebridCloudStore((state) => state.setOpen);
  const cloudItems = useDebridCloudStore((state) => state.items);
  const refreshCloud = useDebridCloudStore((state) => state.refresh);
  const activeCount = cloudItems.filter((item) => item.progress < 100).length;

  // El badge se refresca con un pulso lento: el sondeo de 5 s solo vive en el
  // panel abierto, como pide la especificación.
  useEffect(() => {
    void refreshCloud();
    const timer = window.setInterval(() => void refreshCloud(), 30_000);
    return () => window.clearInterval(timer);
  }, [refreshCloud]);

  return (
    <header
      data-tauri-drag-region
      className="sticky top-0 z-40 flex h-16 shrink-0 items-center gap-5 border-b border-white/5 bg-[#09090f]/90 pl-6 backdrop-blur-xl"
    >
      {/* Marca */}
      <div className="flex shrink-0 items-center gap-2.5" data-tauri-drag-region>
        <BrandLogo />
        <div data-tauri-drag-region>
          <BrandWordmark />
        </div>
      </div>

      {/* Filtros */}
      <nav className="pointer-events-auto flex shrink-0 items-center gap-1 rounded-full border border-white/5 bg-white/[0.03] p-1">
        {TABS.map((item) => {
          const active = tab === item.id;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => setTab(item.id)}
              aria-pressed={active}
              className={`rounded-full px-3 py-1.5 text-[11.5px] font-medium transition ${
                active
                  ? "bg-gradient-to-r from-indigo-500/90 to-purple-600/90 text-white shadow-[0_4px_14px_rgba(99,102,241,0.4)]"
                  : "text-white/50 hover:bg-white/5 hover:text-white/85"
              }`}
            >
              {item.label}
            </button>
          );
        })}
      </nav>

      {/* Búsqueda + acciones */}
      <div className="pointer-events-auto ml-auto flex min-w-0 items-center gap-2">
        <SearchSuggest />

        <button
          type="button"
          onClick={() => setInputOpen(true)}
          className="flex h-9 shrink-0 items-center gap-1.5 rounded-full border border-white/10 bg-white/[0.05] px-3.5 text-[11.5px] font-medium text-white/75 transition hover:border-indigo-400/40 hover:bg-indigo-500/15 hover:text-white"
        >
          <LinkIcon className="h-3.5 w-3.5" />
          Reproducir enlace / Magnet
        </button>
        <button
          type="button"
          onClick={() => openCloud(true)}
          aria-label="Nube y descargas"
          title="Nube y descargas"
          className="relative grid h-9 w-9 shrink-0 place-items-center rounded-full border border-white/10 bg-white/[0.05] text-white/60 transition hover:border-indigo-400/40 hover:bg-indigo-500/15 hover:text-white"
        >
          <CloudDownloadIcon className="h-4 w-4" />
          {activeCount > 0 && (
            <span className="absolute -right-1 -top-1 grid h-4 min-w-4 place-items-center rounded-full bg-gradient-to-r from-indigo-500 to-purple-600 px-1 text-[9px] font-bold leading-none text-white shadow-[0_0_10px_rgba(99,102,241,0.7)]">
              {activeCount}
            </span>
          )}
        </button>
        <button
          type="button"
          onClick={() => openSettings()}
          aria-label="Ajustes"
          title="Ajustes (Ctrl+,)"
          className="grid h-9 w-9 shrink-0 place-items-center rounded-full border border-white/10 bg-white/[0.05] text-white/60 transition hover:border-indigo-400/40 hover:bg-indigo-500/15 hover:text-white"
        >
          <SettingsIcon className="h-4 w-4" />
        </button>
      </div>

      <div className="h-6 w-px shrink-0 bg-white/10" />
      <WindowControls className="h-16 shrink-0" />
    </header>
  );
}

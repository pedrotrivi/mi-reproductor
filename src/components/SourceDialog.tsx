import { FormEvent, useEffect, useState } from "react";
import { detectLinkKind, type LinkProbe } from "../services/debrid";
import { playManualSource } from "../store/catalogStore";
import {
  effectiveProvider,
  openSettings,
  providerName,
  useSettingsStore,
} from "../store/settingsStore";
import { isMagnet, usePlayerStore } from "../store/playerStore";
import { BoltIcon, CloseIcon } from "./Icons";

const KIND_HINT: Record<string, string> = {
  magnet: "Magnet · se resolverá con tu servicio debrid",
  hoster: "Hoster · se desbloqueará con tu servicio debrid",
  direct: "URL directa · se reproduce a través del proxy",
};

export function SourceDialog() {
  const open = usePlayerStore((state) => state.inputOpen);
  const busy = usePlayerStore((state) => state.busy);
  const error = usePlayerStore((state) => state.error);
  const status = usePlayerStore((state) => state.status);
  const setInputOpen = usePlayerStore((state) => state.setInputOpen);
  const source = usePlayerStore((state) => state.source);
  // Se recalcula al cambiar claves o toggles: el diálogo avisa del estado real.
  const provider = useSettingsStore((state) => effectiveProvider(state));
  const alldebridReady = useSettingsStore(
    (state) => state.secrets.alldebrid?.configured === true && state.settings.services.alldebrid?.enabled === true,
  );
  const [draft, setDraft] = useState(source);
  // La clasificación la resuelve el backend (`detect_link_kind`) para que la UI
  // use exactamente la misma lista de hosters que el reproductor.
  const [probe, setProbe] = useState<LinkProbe>({ kind: "empty", hoster: null });

  useEffect(() => {
    let active = true;
    void detectLinkKind(draft).then((next) => {
      if (active) setProbe(next);
    });
    return () => {
      active = false;
    };
  }, [draft]);

  if (!open) return null;

  const magnet = isMagnet(draft);
  const kind = probe.kind;
  const hoster = probe.hoster;
  const providerLabel = provider ? providerName(provider) : null;
  const needsHosterService = (kind === "hoster" || magnet) && !alldebridReady;

  const onSubmit = (event: FormEvent) => {
    event.preventDefault();
    if (!draft.trim()) return;
    void playManualSource(draft);
  };

  const openDebridSettings = () => {
    setInputOpen(false);
    openSettings("services");
  };

  return (
    <div className="pointer-events-auto absolute inset-0 z-40 flex items-center justify-center bg-black/45 backdrop-blur-sm">
      <form
        onSubmit={onSubmit}
        className="w-[min(38rem,calc(100vw-4rem))] overflow-hidden rounded-2xl border border-white/10 bg-[#0d0d16]/90 shadow-[0_32px_80px_rgba(0,0,0,0.7)] backdrop-blur-xl"
      >
        <div className="flex items-center justify-between border-b border-white/5 px-5 py-3.5">
          <div className="flex items-center gap-2">
            <BoltIcon className="h-3.5 w-3.5 text-indigo-300" />
            <p className="text-[10px] font-semibold uppercase tracking-[0.16em] text-white/55">
              Reproducir enlace / Magnet
            </p>
          </div>
          <button
            type="button"
            aria-label="Cerrar"
            onClick={() => setInputOpen(false)}
            className="grid h-7 w-7 place-items-center rounded-lg text-white/45 transition hover:bg-white/10 hover:text-white"
          >
            <CloseIcon className="h-4 w-4" />
          </button>
        </div>

        <div className="space-y-3 px-5 py-4">
          <input
            autoFocus
            value={draft}
            onChange={(event) => setDraft(event.target.value)}
            placeholder="Magnet o URL: 1fichier, MediaFire, Mega, Rapidgator, archivo local…"
            className="h-11 w-full rounded-xl border border-white/10 bg-black/40 px-3.5 text-sm text-white outline-none transition placeholder:text-white/30 focus:border-indigo-400/50 focus:ring-2 focus:ring-indigo-500/20"
          />

          {kind !== "empty" && !error && (
            <p className="flex items-center gap-1.5 font-mono text-[10.5px] text-white/35">
              <span
                className={`h-1.5 w-1.5 rounded-full ${
                  kind === "hoster" ? "bg-emerald-400" : kind === "magnet" ? "bg-indigo-400" : "bg-white/40"
                }`}
              />
              {hoster ? `${hoster} · ${KIND_HINT.hoster}` : KIND_HINT[kind]}
            </p>
          )}

          {needsHosterService && (
            <div className="flex flex-wrap items-center gap-2 rounded-xl border border-amber-400/20 bg-amber-500/[0.08] px-3 py-2">
              <p className="min-w-0 flex-1 text-[11px] text-amber-100/85">
                {kind === "hoster"
                  ? `${hoster ?? "Este hoster"} necesita AllDebrid para desbloquear el archivo.`
                  : "Sin servicio debrid en este PC: conecta AllDebrid, Real-Debrid o TorBox para abrir un magnet."}
              </p>
              <button
                type="button"
                onClick={openDebridSettings}
                className="h-7 shrink-0 rounded-full border border-amber-300/30 bg-amber-400/15 px-3 text-[10.5px] font-medium text-amber-100 transition hover:bg-amber-400/25"
              >
                Conectar
              </button>
            </div>
          )}

          {error && (
            <p className="rounded-lg border border-red-400/20 bg-red-950/40 px-3 py-2 text-xs text-red-200">
              {error}
            </p>
          )}
          {!error && status && (
            <p className="truncate rounded-lg border border-white/5 bg-white/5 px-3 py-2 text-xs text-white/55">
              {status}
            </p>
          )}
        </div>

        <div className="flex items-center justify-between gap-3 border-t border-white/5 px-5 py-3">
          <button
            type="button"
            onClick={openDebridSettings}
            className={`rounded-full border px-3 py-1.5 text-[11px] transition ${
              provider
                ? "border-emerald-400/25 bg-emerald-500/10 text-emerald-200 hover:bg-emerald-500/20"
                : "border-amber-400/30 bg-amber-500/15 text-amber-200 hover:bg-amber-500/25"
            }`}
          >
            {providerLabel ? `${providerLabel} · conectado` : "Conectar debrid"}
          </button>

          <button
            type="submit"
            disabled={busy || !draft.trim()}
            className="h-10 rounded-xl bg-gradient-to-r from-indigo-500 to-purple-600 px-5 text-sm font-semibold text-white shadow-[0_8px_24px_rgba(99,102,241,0.35)] transition hover:brightness-110 disabled:cursor-default disabled:opacity-40"
          >
            {busy ? "Abriendo…" : "Reproducir"}
          </button>
        </div>
      </form>
    </div>
  );
}

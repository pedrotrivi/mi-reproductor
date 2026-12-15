import { FormEvent, ReactNode, useState } from "react";
import { useSettingsStore, type SecretId, type TestResult } from "../../store/settingsStore";
import { AlertIcon, CheckIcon, KeyIcon } from "../Icons";

export type PillTone = "ok" | "warn" | "muted" | "error";

const PILL_STYLES: Record<PillTone, string> = {
  ok: "border-emerald-400/25 bg-emerald-500/15 text-emerald-300",
  warn: "border-amber-400/25 bg-amber-500/15 text-amber-200",
  muted: "border-white/10 bg-white/5 text-white/45",
  error: "border-red-400/25 bg-red-500/15 text-red-200",
};

export function StatusPill({ tone, children }: { tone: PillTone; children: ReactNode }) {
  return (
    <span
      className={`shrink-0 rounded-full border px-2.5 py-0.5 text-[9.5px] font-semibold uppercase tracking-[0.12em] ${PILL_STYLES[tone]}`}
    >
      {children}
    </span>
  );
}

export function SectionHeader({ title, description }: { title: string; description: string }) {
  return (
    <div className="mb-6">
      <h2 className="text-[19px] font-bold tracking-tight text-white">{title}</h2>
      <p className="mt-1.5 max-w-[46rem] text-[12.5px] leading-relaxed text-white/45">{description}</p>
    </div>
  );
}

export function Card({
  children,
  className = "",
}: {
  children: ReactNode;
  className?: string;
}) {
  return (
    <div
      className={`rounded-2xl border border-white/[0.08] bg-white/[0.025] p-5 shadow-[0_16px_40px_rgba(0,0,0,0.35)] ${className}`}
    >
      {children}
    </div>
  );
}

export function SettingRow({
  title,
  description,
  children,
  last = false,
}: {
  title: string;
  description?: string;
  children: ReactNode;
  last?: boolean;
}) {
  return (
    <div
      className={`flex items-center justify-between gap-6 py-3.5 ${last ? "" : "border-b border-white/[0.06]"}`}
    >
      <div className="min-w-0">
        <p className="text-[12.5px] font-medium text-white/85">{title}</p>
        {description && <p className="mt-0.5 text-[11px] leading-relaxed text-white/35">{description}</p>}
      </div>
      <div className="shrink-0">{children}</div>
    </div>
  );
}

export function Toggle({
  checked,
  onChange,
  label,
  disabled = false,
}: {
  checked: boolean;
  onChange: (value: boolean) => void;
  label: string;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={`relative h-6 w-11 shrink-0 rounded-full border transition disabled:opacity-40 ${
        checked
          ? "border-indigo-300/40 bg-gradient-to-r from-indigo-500 to-purple-600"
          : "border-white/10 bg-white/[0.06]"
      }`}
    >
      <span
        className={`absolute top-0.5 rounded-full bg-white shadow transition-all ${
          checked ? "left-[1.4rem]" : "left-0.5"
        }`}
        style={{ height: "1.125rem", width: "1.125rem" }}
      />
    </button>
  );
}

/**
 * Grupo de opciones exclusivas en tarjetas-píldora. Se usa para el sistema de
 * altavoces y los presets de EQ (Ajustes y ecualización en vivo del OSD).
 */
export function ChoicePills<T extends string>({
  options,
  value,
  onChange,
  disabled = false,
  columns = 2,
  compact = false,
}: {
  options: Array<{ id: T; label: string; hint?: string }>;
  value: T;
  onChange: (value: T) => void;
  disabled?: boolean;
  columns?: 1 | 2 | 3 | 4;
  compact?: boolean;
}) {
  const grid = ["grid-cols-1", "grid-cols-2", "grid-cols-3", "grid-cols-4"][columns - 1];
  return (
    <div role="radiogroup" className={`grid gap-1.5 ${grid}`}>
      {options.map((option) => {
        const active = option.id === value;
        return (
          <button
            key={option.id}
            type="button"
            role="radio"
            aria-checked={active}
            disabled={disabled}
            onClick={() => onChange(option.id)}
            className={`rounded-xl border text-left transition disabled:cursor-default disabled:opacity-35 ${
              compact ? "px-2.5 py-1.5 text-center" : "px-3 py-2.5"
            } ${
              active
                ? "border-indigo-400/40 bg-indigo-500/20 text-white shadow-[0_0_0_1px_rgba(129,140,248,0.15)]"
                : "border-white/[0.08] bg-white/[0.03] text-white/65 hover:border-white/15 hover:bg-white/[0.06] hover:text-white"
            }`}
          >
            <span className={`block font-semibold ${compact ? "text-[11px]" : "text-[12px]"}`}>
              {option.label}
            </span>
            {option.hint && (
              <span className="mt-0.5 block text-[10px] leading-snug text-white/35">
                {option.hint}
              </span>
            )}
          </button>
        );
      })}
    </div>
  );
}

/** Botón pequeño con estilo de píldora. */export function GhostButton({
  children,
  onClick,
  tone = "neutral",
  disabled = false,
}: {
  children: ReactNode;
  onClick: () => void;
  tone?: "neutral" | "primary" | "danger";
  disabled?: boolean;
}) {
  const styles = {
    neutral: "border-white/10 bg-white/5 text-white/70 hover:bg-white/10 hover:text-white",
    primary:
      "border-indigo-400/30 bg-indigo-500/15 text-indigo-100 hover:bg-indigo-500/25 hover:text-white",
    danger: "border-red-400/25 bg-red-500/10 text-red-200 hover:bg-red-500/20 hover:text-red-100",
  }[tone];
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      className={`h-8 shrink-0 rounded-full border px-3 text-[11px] font-medium transition disabled:cursor-default disabled:opacity-40 ${styles}`}
    >
      {children}
    </button>
  );
}

export function ServiceCard({
  name,
  description,
  tone,
  statusLabel,
  children,
}: {
  name: string;
  description: string;
  tone: PillTone;
  statusLabel: string;
  children: ReactNode;
}) {
  return (
    <Card>
      <div className="flex items-start justify-between gap-4">
        <div className="flex min-w-0 gap-3">
          <div className="grid h-9 w-9 shrink-0 place-items-center rounded-xl border border-white/10 bg-white/[0.04] text-indigo-200">
            <KeyIcon className="h-4 w-4" />
          </div>
          <div className="min-w-0">
            <p className="text-[13.5px] font-semibold text-white">{name}</p>
            <p className="mt-0.5 text-[11.5px] leading-relaxed text-white/40">{description}</p>
          </div>
        </div>
        <StatusPill tone={tone}>{statusLabel}</StatusPill>
      </div>
      <div className="mt-4 border-t border-white/[0.06] pt-4">{children}</div>
    </Card>
  );
}

function TestBanner({ test }: { test: TestResult | "testing" | string | undefined }) {
  if (!test) return null;
  if (test === "testing") {
    return (
      <p className="mt-2 rounded-lg border border-white/5 bg-white/5 px-3 py-2 text-[11px] text-white/55">
        Comprobando la conexión…
      </p>
    );
  }
  if (typeof test === "string") {
    return (
      <p className="mt-2 flex items-start gap-2 rounded-lg border border-red-400/20 bg-red-950/40 px-3 py-2 text-[11px] text-red-200">
        <AlertIcon className="mt-px h-3.5 w-3.5 shrink-0" />
        {test}
      </p>
    );
  }
  const date = test.expires ? new Date(test.expires) : null;
  const expires =
    date && !Number.isNaN(date.getTime())
      ? date.toLocaleDateString("es-ES", { day: "2-digit", month: "short", year: "numeric" })
      : null;
  return (
    <div className="mt-2 rounded-lg border border-emerald-400/20 bg-emerald-500/[0.07] px-3 py-2">
      <p className="flex items-center gap-1.5 text-[11px] font-medium text-emerald-200">
        <CheckIcon className="h-3 w-3" />
        {test.detail ?? "Conexión correcta"}
      </p>
      {(test.account || test.plan) && (
        <p className="mt-1 text-[11px] text-white/50">
          {[test.account, test.plan].filter(Boolean).join(" · ")}
          {expires ? ` · hasta ${expires}` : ""}
        </p>
      )}
    </div>
  );
}

export function SecretField({
  id,
  placeholder,
  hint,
  docsLabel,
  docsValue,
}: {
  id: SecretId;
  placeholder: string;
  hint?: string;
  docsLabel?: string;
  docsValue?: string;
}) {
  const status = useSettingsStore((state) => state.secrets[id]);
  const busy = useSettingsStore((state) => state.busy === id);
  const test = useSettingsStore((state) => state.tests[id]);
  const saveSecret = useSettingsStore((state) => state.saveSecret);
  const clearSecret = useSettingsStore((state) => state.clearSecret);
  const testService = useSettingsStore((state) => state.testService);

  const [draft, setDraft] = useState("");
  const [editing, setEditing] = useState(false);
  const [copied, setCopied] = useState(false);

  const configured = status.configured;
  const showInput = !configured || editing;

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!draft.trim()) return;
    const ok = await saveSecret(id, draft.trim());
    if (ok) {
      setDraft("");
      setEditing(false);
    }
  };

  const copyDocs = async () => {
    if (!docsValue) return;
    try {
      await navigator.clipboard.writeText(docsValue);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    } catch {
      /* sin permiso de portapapeles: el texto ya está visible */
    }
  };

  return (
    <div>
      {configured && !editing && (
        <div className="flex flex-wrap items-center gap-2">
          <span className="rounded-lg border border-white/10 bg-black/30 px-3 py-1.5 font-mono text-[11.5px] text-white/60">
            {status.masked ?? "••••"}
          </span>
          <span className="text-[10.5px] text-white/30">
            {status.source === "keyring"
              ? "Administrador de credenciales · este PC"
              : "Solo desarrollo (.env)"}
          </span>
          <div className="ml-auto flex gap-2">
            <GhostButton onClick={() => void testService(id)} disabled={busy}>
              Probar
            </GhostButton>
            <GhostButton onClick={() => setEditing(true)} disabled={busy}>
              Sustituir
            </GhostButton>
            <GhostButton tone="danger" onClick={() => void clearSecret(id)} disabled={busy}>
              Desconectar
            </GhostButton>
          </div>
        </div>
      )}

      {showInput && (
        <form onSubmit={submit} className="flex flex-wrap items-center gap-2">
          <input
            type="password"
            value={draft}
            onChange={(event) => setDraft(event.target.value)}
            placeholder={placeholder}
            autoComplete="off"
            spellCheck={false}
            className="h-9 min-w-[14rem] flex-1 rounded-xl border border-white/10 bg-black/40 px-3 font-mono text-[11.5px] text-white outline-none transition placeholder:text-white/25 focus:border-indigo-400/50 focus:ring-2 focus:ring-indigo-500/15"
          />
          <button
            type="submit"
            disabled={busy || !draft.trim()}
            className="h-8 shrink-0 rounded-full border border-indigo-400/30 bg-indigo-500/15 px-3 text-[11px] font-medium text-indigo-100 transition hover:bg-indigo-500/25 hover:text-white disabled:cursor-default disabled:opacity-40"
          >
            {busy ? "Guardando…" : "Guardar"}
          </button>
          {configured && (
            <GhostButton
              onClick={() => {
                setEditing(false);
                setDraft("");
              }}
              disabled={busy}
            >
              Cancelar
            </GhostButton>
          )}
          {!configured && (
            <GhostButton onClick={() => void testService(id)} disabled={busy}>
              Probar
            </GhostButton>
          )}
        </form>
      )}

      {hint && <p className="mt-2 text-[10.5px] leading-relaxed text-white/30">{hint}</p>}
      {docsValue && (
        <p className="mt-1.5 flex items-center gap-2 text-[10.5px] text-white/30">
          <span className="text-white/40">{docsLabel ?? "Consíguela en"}</span>
          <span className="rounded border border-white/10 bg-black/30 px-1.5 py-0.5 font-mono text-white/50">
            {docsValue}
          </span>
          <button
            type="button"
            onClick={() => void copyDocs()}
            className="text-indigo-300/80 transition hover:text-indigo-200"
          >
            {copied ? "Copiado" : "Copiar"}
          </button>
        </p>
      )}
      <TestBanner test={test} />
    </div>
  );
}

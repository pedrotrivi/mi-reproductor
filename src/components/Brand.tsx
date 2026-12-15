import logo from "../assets/logo.png";

/** Cuadrado con el logo de la app (cabecera del catálogo y bienvenida). */
export function BrandLogo({ className = "h-9 w-9" }: { className?: string }) {
  return (
    <div
      className={`${className} shrink-0 overflow-hidden rounded-xl bg-black/40 ring-1 ring-white/10 shadow-[0_6px_22px_rgba(99,102,241,0.45)]`}
    >
      <img src={logo} alt="TRVideos" className="h-full w-full object-cover" draggable={false} />
    </div>
  );
}

/** Nombre y lema de la app. */
export function BrandWordmark() {
  return (
    <div className="leading-none">
      <p className="text-[13px] font-bold tracking-[0.22em] text-white">TRVideos</p>
      <p className="mt-1 text-[8.5px] font-medium uppercase tracking-[0.28em] text-indigo-300/70">
        4K · HDR · Atmos
      </p>
    </div>
  );
}

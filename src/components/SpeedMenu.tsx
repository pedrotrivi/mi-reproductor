import { changeSpeed, usePlayerStore } from "../store/playerStore";
import { CheckIcon, ChevronDownIcon } from "./Icons";

const SPEEDS = [1, 1.25, 1.5, 2] as const;

export function SpeedMenu() {
  const speed = usePlayerStore((state) => state.speed);
  const open = usePlayerStore((state) => state.speedMenuOpen);
  const setOpen = usePlayerStore((state) => state.setSpeedMenuOpen);

  return (
    <div className="relative">
      <button
        type="button"
        onClick={() => setOpen(!open)}
        aria-haspopup="menu"
        aria-expanded={open}
        className="flex h-9 items-center gap-1.5 rounded-full border border-white/10 bg-white/5 px-3 text-xs font-medium text-white/85 backdrop-blur-xl transition hover:bg-white/10 hover:text-white"
      >
        {speed.toFixed(2).replace(/0$/, "")}x
        <ChevronDownIcon className={`h-3.5 w-3.5 transition-transform ${open ? "rotate-180" : ""}`} />
      </button>

      {open && (
        <div
          role="menu"
          className="absolute bottom-[calc(100%+0.6rem)] left-1/2 w-32 -translate-x-1/2 overflow-hidden rounded-xl border border-white/10 bg-[#0d0d16]/90 p-1 shadow-2xl backdrop-blur-xl"
        >
          {SPEEDS.map((value) => {
            const active = Math.abs(speed - value) < 0.01;
            return (
              <button
                key={value}
                role="menuitemradio"
                aria-checked={active}
                type="button"
                onClick={() => void changeSpeed(value)}
                className={`flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-xs transition ${
                  active
                    ? "bg-indigo-500/20 text-indigo-200"
                    : "text-white/75 hover:bg-white/10 hover:text-white"
                }`}
              >
                {value === 1 ? "Normal" : `${value}x`}
                {active && <CheckIcon className="h-3.5 w-3.5" />}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}

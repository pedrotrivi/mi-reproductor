import type { ReactNode, SVGProps } from "react";

type IconProps = SVGProps<SVGSVGElement>;

function Base({ children, ...props }: IconProps & { children: ReactNode }) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.8}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      {...props}
    >
      {children}
    </svg>
  );
}

export const PlayIcon = (props: IconProps) => (
  <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" {...props}>
    <path d="M8 5.5v13a1 1 0 0 0 1.52.85l10-6.5a1 1 0 0 0 0-1.7l-10-6.5A1 1 0 0 0 8 5.5Z" />
  </svg>
);

export const PauseIcon = (props: IconProps) => (
  <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" {...props}>
    <rect x="6.5" y="5" width="4" height="14" rx="1.2" />
    <rect x="13.5" y="5" width="4" height="14" rx="1.2" />
  </svg>
);

export const Back10Icon = (props: IconProps) => (
  <Base {...props}>
    <path d="M4 5v5h5" />
    <path d="M4.6 10a8 8 0 1 1 1.2 6.4" />
    <text x="12" y="16.5" textAnchor="middle" fontSize="7" fill="currentColor" stroke="none">
      10
    </text>
  </Base>
);

export const Forward10Icon = (props: IconProps) => (
  <Base {...props}>
    <path d="M20 5v5h-5" />
    <path d="M19.4 10a8 8 0 1 0-1.2 6.4" />
    <text x="12" y="16.5" textAnchor="middle" fontSize="7" fill="currentColor" stroke="none">
      10
    </text>
  </Base>
);

export const VolumeIcon = (props: IconProps) => (
  <Base {...props}>
    <path d="M4 10v4h3l4 3.5v-11L7 10H4Z" />
    <path d="M15.5 9.2a4 4 0 0 1 0 5.6" />
    <path d="M18 7a7.5 7.5 0 0 1 0 10" />
  </Base>
);

export const MutedIcon = (props: IconProps) => (
  <Base {...props}>
    <path d="M4 10v4h3l4 3.5v-11L7 10H4Z" />
    <path d="m16 10 4 4" />
    <path d="m20 10-4 4" />
  </Base>
);

export const StatsIcon = (props: IconProps) => (
  <Base {...props}>
    <path d="M4 19h16" />
    <path d="M7 19v-6" />
    <path d="M12 19V7" />
    <path d="M17 19v-9" />
  </Base>
);

export const SubtitlesIcon = (props: IconProps) => (
  <Base {...props}>
    <rect x="3" y="5.5" width="18" height="13" rx="2.5" />
    <path d="M6.5 11h4" />
    <path d="M13 11h4.5" />
    <path d="M6.5 14.5h6" />
    <path d="M15 14.5h2.5" />
  </Base>
);

export const FullscreenIcon = (props: IconProps) => (
  <Base {...props}>
    <path d="M4 9V5.5A1.5 1.5 0 0 1 5.5 4H9" />
    <path d="M15 4h3.5A1.5 1.5 0 0 1 20 5.5V9" />
    <path d="M20 15v3.5a1.5 1.5 0 0 1-1.5 1.5H15" />
    <path d="M9 20H5.5A1.5 1.5 0 0 1 4 18.5V15" />
  </Base>
);

export const ExitFullscreenIcon = (props: IconProps) => (
  <Base {...props}>
    <path d="M9 4v3.5A1.5 1.5 0 0 1 7.5 9H4" />
    <path d="M15 4v3.5A1.5 1.5 0 0 0 16.5 9H20" />
    <path d="M20 15h-3.5A1.5 1.5 0 0 0 15 16.5V20" />
    <path d="M4 15h3.5A1.5 1.5 0 0 1 9 16.5V20" />
  </Base>
);

export const ChevronLeftIcon = (props: IconProps) => (
  <Base {...props}>
    <path d="M14.5 5 8 12l6.5 7" />
  </Base>
);

export const ChevronDownIcon = (props: IconProps) => (
  <Base {...props}>
    <path d="m6 9.5 6 6 6-6" />
  </Base>
);

export const BoltIcon = (props: IconProps) => (
  <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" {...props}>
    <path d="M13.4 2 5 13.2h5.1L9.4 22 19 10.4h-5.4L13.4 2Z" />
  </svg>
);

export const CheckIcon = (props: IconProps) => (
  <Base strokeWidth={2.4} {...props}>
    <path d="m5 12.5 4.5 4.5L19 7" />
  </Base>
);

export const CloseIcon = (props: IconProps) => (
  <Base {...props}>
    <path d="m6 6 12 12" />
    <path d="m18 6-12 12" />
  </Base>
);

export const SpeakerOffIcon = MutedIcon;

export const SearchIcon = (props: IconProps) => (
  <Base {...props}>
    <circle cx="11" cy="11" r="6.5" />
    <path d="m16 16 4 4" />
  </Base>
);

export const StarIcon = (props: IconProps) => (
  <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" {...props}>
    <path d="M12 3.2l2.6 5.4 5.9.8-4.3 4.1 1.1 5.9L12 16.6 6.7 19.4l1.1-5.9L3.5 9.4l5.9-.8L12 3.2Z" />
  </svg>
);

export const PlusIcon = (props: IconProps) => (
  <Base strokeWidth={2} {...props}>
    <path d="M12 5v14" />
    <path d="M5 12h14" />
  </Base>
);

export const ChevronRightIcon = (props: IconProps) => (
  <Base {...props}>
    <path d="m9.5 5 6.5 7-6.5 7" />
  </Base>
);

export const ClockIcon = (props: IconProps) => (
  <Base {...props}>
    <circle cx="12" cy="12" r="8.5" />
    <path d="M12 7.5V12l3 2" />
  </Base>
);

export const FilmIcon = (props: IconProps) => (
  <Base {...props}>
    <rect x="3" y="4.5" width="18" height="15" rx="2.5" />
    <path d="M7.5 4.5v15" />
    <path d="M16.5 4.5v15" />
    <path d="M3 12h18" />
  </Base>
);

export const TvIcon = (props: IconProps) => (
  <Base {...props}>
    <rect x="3" y="7" width="18" height="12" rx="2.5" />
    <path d="m8 3 4 4 4-4" />
  </Base>
);

export const LayersIcon = (props: IconProps) => (
  <Base {...props}>
    <path d="m12 3 8.5 4.5L12 12 3.5 7.5 12 3Z" />
    <path d="m3.5 12 8.5 4.5L20.5 12" />
    <path d="m3.5 16.5 8.5 4.5 8.5-4.5" />
  </Base>
);

export const LinkIcon = (props: IconProps) => (
  <Base {...props}>
    <path d="M10 13.8a3.6 3.6 0 0 0 5.1 0l2.6-2.6a3.6 3.6 0 0 0-5.1-5.1L11.2 7.5" />
    <path d="M14 10.2a3.6 3.6 0 0 0-5.1 0l-2.6 2.6a3.6 3.6 0 0 0 5.1 5.1l1.4-1.4" />
  </Base>
);

export const TrashIcon = (props: IconProps) => (
  <Base {...props}>
    <path d="M4.5 7h15" />
    <path d="M9.5 7V5.2A1.2 1.2 0 0 1 10.7 4h2.6a1.2 1.2 0 0 1 1.2 1.2V7" />
    <path d="M6.5 7l.8 12a1.5 1.5 0 0 0 1.5 1.4h6.4a1.5 1.5 0 0 0 1.5-1.4l.8-12" />
  </Base>
);

export const InfoIcon = (props: IconProps) => (
  <Base {...props}>
    <circle cx="12" cy="12" r="8.5" />
    <path d="M12 11v5.5" />
    <path d="M12 8h.01" />
  </Base>
);

export const SettingsIcon = (props: IconProps) => (
  <Base {...props}>
    <circle cx="12" cy="12" r="3.2" />
    <path d="M19.4 14.6a1.6 1.6 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.6 1.6 0 0 0-1.8-.3 1.6 1.6 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.2a1.6 1.6 0 0 0-1-1.5 1.6 1.6 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.6 1.6 0 0 0 .3-1.8 1.6 1.6 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.2a1.6 1.6 0 0 0 1.5-1 1.6 1.6 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.6 1.6 0 0 0 1.8.3H9a1.6 1.6 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.2a1.6 1.6 0 0 0 1 1.5 1.6 1.6 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.6 1.6 0 0 0-.3 1.8V9a1.6 1.6 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.2a1.6 1.6 0 0 0-1.4 1Z" />
  </Base>
);

export const KeyIcon = (props: IconProps) => (
  <Base {...props}>
    <circle cx="8" cy="15" r="3.5" />
    <path d="M10.5 12.5 19 4" />
    <path d="M16.5 6.5 19 9" />
    <path d="M14 9 16.5 11.5" />
  </Base>
);

export const ShieldIcon = (props: IconProps) => (
  <Base {...props}>
    <path d="M12 3.5 5 6v5.5c0 4.2 2.9 7.6 7 9 4.1-1.4 7-4.8 7-9V6l-7-2.5Z" />
    <path d="m9 12 2.2 2.2L15.5 10" />
  </Base>
);

export const DatabaseIcon = (props: IconProps) => (
  <Base {...props}>
    <ellipse cx="12" cy="6" rx="7.5" ry="2.8" />
    <path d="M4.5 6v6c0 1.5 3.4 2.8 7.5 2.8s7.5-1.3 7.5-2.8V6" />
    <path d="M4.5 12v6c0 1.5 3.4 2.8 7.5 2.8s7.5-1.3 7.5-2.8v-6" />
  </Base>
);

export const RefreshIcon = (props: IconProps) => (
  <Base {...props}>
    <path d="M20 11.5a8 8 0 0 1-13.7 5.6L4 14.8" />
    <path d="M4 19v-4.2h4.2" />
    <path d="M4 12.5a8 8 0 0 1 13.7-5.6L20 9.2" />
    <path d="M20 5v4.2h-4.2" />
  </Base>
);

export const CloudDownloadIcon = (props: IconProps) => (
  <Base {...props}>
    <path d="M6.5 19.5a4 4 0 0 1-.6-7.96A5.5 5.5 0 0 1 16.7 8.9 4.25 4.25 0 0 1 18.5 17h-1" />
    <path d="M12 12v7" />
    <path d="m9.5 16.5 2.5 2.5 2.5-2.5" />
  </Base>
);

export const AlertIcon = (props: IconProps) => (
  <Base {...props}>
    <path d="M12 4.5 3 20h18L12 4.5Z" />
    <path d="M12 10v4.5" />
    <path d="M12 17.6h.01" />
  </Base>
);

import type { SVGProps } from "react";

export interface IconProps extends SVGProps<SVGSVGElement> {
  size?: number;
}

const baseProps = (size: number): SVGProps<SVGSVGElement> => ({
  width: size,
  height: size,
  viewBox: "0 0 24 24",
  fill: "none",
  stroke: "currentColor",
  strokeWidth: 1.5,
  strokeLinecap: "round",
  strokeLinejoin: "round",
  "aria-hidden": true,
});

/**
 * Gloss signature mark: precision marginalia bar beside dual annotation lines.
 */
export function MarginaliaIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <path d="M5.5 4.5v15" strokeWidth={2.1} />
      <path d="M10.5 7.5h8" strokeWidth={1.7} />
      <path d="M10.5 12h6.5" strokeWidth={1.7} />
      <path d="M10.5 16.5h4.5" strokeWidth={1.7} />
    </svg>
  );
}

export function ChevronDownIcon({ size = 14, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <path d="m6.5 9.5 5.5 5.5 5.5-5.5" />
    </svg>
  );
}

export function HistoryIcon({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <path d="M3.5 12a8.5 8.5 0 1 0 2.5-6.05L3.5 8.5" />
      <path d="M3.5 4v4.5H8" />
      <path d="M12 7.5v4.8l3.2 1.9" />
    </svg>
  );
}

export function SearchIcon({ size = 14, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <circle cx="11" cy="11" r="6.5" />
      <path d="m16 16 4.2 4.2" />
    </svg>
  );
}

export function StarIcon({
  size = 14,
  filled = false,
  ...props
}: IconProps & { filled?: boolean }) {
  return (
    <svg {...baseProps(size)} {...props}>
      <path
        d="m12 3.8 2.45 4.96 5.47.8-3.96 3.86.93 5.45L12 16.3l-4.89 2.57.93-5.45L4.08 9.56l5.47-.8L12 3.8Z"
        fill={filled ? "currentColor" : "none"}
        fillOpacity={filled ? 0.24 : 0}
      />
    </svg>
  );
}

export function TrashIcon({ size = 14, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <path d="M4.5 7h15" />
      <path d="M9.5 4h5" />
      <path d="M6.5 7l.9 12a1.5 1.5 0 0 0 1.5 1.4h6.2a1.5 1.5 0 0 0 1.5-1.4l.9-12" />
      <path d="M10 11v5.5" />
      <path d="M14 11v5.5" />
    </svg>
  );
}

export function GlobeIcon({ size = 14, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M3.5 12h17" />
      <path d="M12 3.5a12.5 12.5 0 0 1 3.4 8.5 12.5 12.5 0 0 1-3.4 8.5 12.5 12.5 0 0 1-3.4-8.5A12.5 12.5 0 0 1 12 3.5Z" />
    </svg>
  );
}

export function DiamondIcon({ size = 14, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <path d="M12 3.5 14.4 9.6 20.5 12l-6.1 2.4L12 20.5l-2.4-6.1L3.5 12l6.1-2.4L12 3.5Z" />
    </svg>
  );
}

/**
 * DeepSeek geometric whale-wave emblem at matching 1.5px stroke weight.
 */
export function DeepSeekIcon({ size = 14, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <path d="M3.5 14.2c0-3.9 3.1-6.7 7.3-6.7 3.2 0 5.4 1.6 6.2 4.3l3-2.3c.5 1.8-.2 3.8-1.5 4.9 1 .6 1.6 1.6 1.7 2.6-1.5-.2-2.8-.8-3.8-1.6-1.3 1-3.1 1.6-5.6 1.6-4.2 0-7.3-1.1-7.3-2.8Z" />
      <circle cx="8.3" cy="12" r="0.9" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function PinIcon({
  size = 15,
  pinned = false,
  ...props
}: IconProps & { pinned?: boolean }) {
  return (
    <svg {...baseProps(size)} {...props}>
      <path
        d="M9 4.5h6l-1 5 3 2.5v1.5H7V12l3-2.5-1-5Z"
        fill={pinned ? "currentColor" : "none"}
        fillOpacity={pinned ? 0.2 : 0}
      />
      <path d="M12 13.5V20" />
    </svg>
  );
}

export function SunIcon({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <circle cx="12" cy="12" r="4" />
      <path d="M12 3v2" />
      <path d="M12 19v2" />
      <path d="m5.64 5.64 1.41 1.41" />
      <path d="m16.95 16.95 1.41 1.41" />
      <path d="M3 12h2" />
      <path d="M19 12h2" />
      <path d="m5.64 18.36 1.41-1.41" />
      <path d="m16.95 7.05 1.41-1.41" />
    </svg>
  );
}

export function MoonIcon({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <path d="M19.5 14.2A7.5 7.5 0 0 1 9.8 4.5a7.5 7.5 0 1 0 9.7 9.7Z" />
    </svg>
  );
}

export function MonitorIcon({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <rect x="3.5" y="4.5" width="17" height="11.5" rx="2" />
      <path d="M8.5 19.5h7" />
      <path d="M12 16v3.5" />
    </svg>
  );
}

export function SettingsIcon({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <circle cx="12" cy="12" r="3" />
      <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a1.8 1.8 0 0 1-2.55 2.55l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a1.8 1.8 0 0 1-3.6 0v-.09a1.65 1.65 0 0 0-1.08-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a1.8 1.8 0 1 1-2.55-2.55l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a1.8 1.8 0 0 1 0-3.6h.09a1.65 1.65 0 0 0 1.51-1.08 1.65 1.65 0 0 0-.33-1.82l-.06-.06a1.8 1.8 0 1 1 2.55-2.55l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a1.8 1.8 0 0 1 3.6 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a1.8 1.8 0 1 1 2.55 2.55l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a1.8 1.8 0 0 1 0 3.6h-.09a1.65 1.65 0 0 0-1.51 1Z" />
    </svg>
  );
}

export function CloseIcon({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <path d="M6.5 6.5 17.5 17.5" />
      <path d="M17.5 6.5 6.5 17.5" />
    </svg>
  );
}

export function ArrowLeftIcon({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <path d="M19 12H5.5" />
      <path d="m11 6.5-5.5 5.5 5.5 5.5" />
    </svg>
  );
}

export function CopyIcon({ size = 14, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <rect x="9" y="9" width="11" height="11" rx="2" />
      <path d="M5 15H4.5A1.5 1.5 0 0 1 3 13.5v-9A1.5 1.5 0 0 1 4.5 3h9A1.5 1.5 0 0 1 15 4.5V5" />
    </svg>
  );
}

export function CheckIcon({ size = 14, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <path d="m5 12.5 4.5 4.5L19 7.5" />
    </svg>
  );
}

export function RefreshIcon({ size = 14, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <path d="M20 11a8 8 0 0 0-14.5-4.6L4 8" />
      <path d="M4 4v4h4" />
      <path d="M4 13a8 8 0 0 0 14.5 4.6L20 16" />
      <path d="M20 20v-4h-4" />
    </svg>
  );
}

export function StopIcon({ size = 13, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <rect
        x="6.5"
        y="6.5"
        width="11"
        height="11"
        rx="2"
        fill="currentColor"
        fillOpacity={0.18}
      />
    </svg>
  );
}

export function ReturnIcon({ size = 13, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <path d="M19 5v6.5a2 2 0 0 1-2 2H6" />
      <path d="m10 9.5-4 4 4 4" />
    </svg>
  );
}

export function EyeIcon({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <path d="M2.5 12s3.5-6.5 9.5-6.5 9.5 6.5 9.5 6.5-3.5 6.5-9.5 6.5S2.5 12 2.5 12Z" />
      <circle cx="12" cy="12" r="2.75" />
    </svg>
  );
}

export function EyeOffIcon({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <path d="M3 3l18 18" />
      <path d="M10.6 10.6a2.75 2.75 0 0 0 3.8 3.8" />
      <path d="M9.4 5.7A9.7 9.7 0 0 1 12 5.5c6 0 9.5 6.5 9.5 6.5a16.4 16.4 0 0 1-3.3 4.1" />
      <path d="M6.2 7.5A16.5 16.5 0 0 0 2.5 12s3.5 6.5 9.5 6.5c1.5 0 2.9-.3 4.1-.9" />
    </svg>
  );
}

export function KeyIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <circle cx="8" cy="14" r="4" />
      <path d="m10.8 11.2 8.2-8.2" />
      <path d="m16 6 2.5 2.5" />
      <path d="m18.5 3.5 2 2" />
    </svg>
  );
}

export function AlertCircleIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <circle cx="12" cy="12" r="9" />
      <path d="M12 8v4.5" />
      <path d="M12 16h.01" strokeWidth={2} />
    </svg>
  );
}

export function LoaderIcon({ size = 14, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <path d="M12 3a9 9 0 0 1 9 9" />
      <path d="M12 3a9 9 0 1 0 9 9" strokeOpacity={0.22} />
    </svg>
  );
}

export function PlugIcon({ size = 14, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <path d="M12 22v-5" />
      <path d="M9 8V3" />
      <path d="M15 8V3" />
      <path d="M7 8h10v4a5 5 0 0 1-10 0V8Z" />
    </svg>
  );
}

export function ExpandHeightIcon({ size = 13, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <path d="m8 9 4-4 4 4" />
      <path d="m8 15 4 4 4-4" />
    </svg>
  );
}

export function CompressHeightIcon({ size = 13, ...props }: IconProps) {
  return (
    <svg {...baseProps(size)} {...props}>
      <path d="m8 5 4 4 4-4" />
      <path d="m8 19 4-4 4 4" />
    </svg>
  );
}

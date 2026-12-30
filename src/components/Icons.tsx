import type { SVGProps } from "react";

interface IconProps extends SVGProps<SVGSVGElement> {
  size?: number;
}

function baseProps(size: number, props: IconProps) {
  const { size: _unused, ...rest } = props;
  return {
    width: size,
    height: size,
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 1.8,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const,
    "aria-hidden": true,
    ...rest,
  };
}

/** Original folded-finch geometric brand mark echoing ReelFinch-study.png. */
export function FinchMark({ size = 28, ...rest }: IconProps) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 100 100"
      fill="none"
      aria-hidden="true"
      {...rest}
    >
      <polygon points="4,77 34,42 43,60 10,79" fill="#DC5610" />
      <polygon points="4,77 10,79 28,70 34,54" fill="#B03806" />
      <polygon points="30,62 58,60 29,95 26,90" fill="#DC5610" />
      <polygon points="29,95 58,60 47,75" fill="#B03806" />
      <polygon points="40,27 73,30 59,64 24,66 32,41" fill="#FF812D" />
      <polygon points="73,30 77,46 59,64" fill="#DC5610" />
      <polygon points="73,30 56,46 59,64" fill="#F46C18" />
      <polygon points="40,27 61,18 73,30 54,33" fill="#FF9644" />
      <polygon points="48,11 70,9 83,16 61,20 40,27" fill="#FF9644" />
      <polygon points="61,20 83,16 95,25 75,28 73,30" fill="#FF812D" />
      <polygon points="75,28 95,25 77,23" fill="#B03806" />
      <polygon points="41,39 41,61 60,50" fill="#151515" />
    </svg>
  );
}

export function IconDownload({ size = 18, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="M12 4v11" />
      <path d="m7.5 10.5 4.5 4.5 4.5-4.5" />
      <path d="M4 18.5h16" />
    </svg>
  );
}

export function IconQueue({ size = 18, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="M4 6.5h16" />
      <path d="M4 12h11" />
      <path d="M4 17.5h8" />
      <circle cx="18" cy="15.5" r="2.5" />
    </svg>
  );
}

export function IconLibrary({ size = 18, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <rect x="4" y="4.5" width="16" height="15" rx="2.5" />
      <polygon points="10.2,9 10.2,15 15.2,12" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function IconSettings({ size = 18, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="M9.82 5.67L10.13 2.79L13.87 2.79L14.18 5.67A6.7 6.7 0 0 1 16.4 6.94L19.04 5.77L20.91 9.02L18.58 10.72A6.7 6.7 0 0 1 18.58 13.28L20.91 14.98L19.04 18.23L16.4 17.06A6.7 6.7 0 0 1 14.18 18.33L13.87 21.21L10.13 21.21L9.82 18.33A6.7 6.7 0 0 1 7.6 17.06L4.96 18.23L3.09 14.98L5.42 13.28A6.7 6.7 0 0 1 5.42 10.72L3.09 9.02L4.96 5.77L7.6 6.94A6.7 6.7 0 0 1 9.82 5.67Z" />
      <circle cx="12" cy="12" r="2.7" />
    </svg>
  );
}

export function IconSun({ size = 16, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <circle cx="12" cy="12" r="4" />
      <path d="M12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2M5.3 5.3l1.4 1.4M17.3 17.3l1.4 1.4M5.3 18.7l1.4-1.4M17.3 6.7l1.4-1.4" />
    </svg>
  );
}

export function IconMoon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="M19.5 14.2A7.8 7.8 0 0 1 9.8 4.5a8 8 0 1 0 9.7 9.7Z" />
    </svg>
  );
}

export function IconMonitor({ size = 16, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <rect x="3" y="4" width="18" height="12.5" rx="2" />
      <path d="M8.5 20h7M12 16.5V20" />
    </svg>
  );
}

export function IconGlobe({ size = 16, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M3.5 12h17M12 3.5a13 13 0 0 1 0 17M12 3.5a13 13 0 0 0 0 17" />
    </svg>
  );
}

export function IconFolder({ size = 16, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="M3.5 7.5a2 2 0 0 1 2-2H9l2 2h7.5a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2Z" />
    </svg>
  );
}

export function IconPin({ size = 15, filled = false, ...props }: IconProps & { filled?: boolean }) {
  return (
    <svg {...baseProps(size, props)} fill={filled ? "currentColor" : "none"}>
      <path d="M9 4h6l-1 5 3 3H7l3-3-1-5Z" />
      <path d="M12 12v8" />
    </svg>
  );
}

export function IconPlay({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <polygon points="7,5 19,12 7,19" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function IconPause({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <rect x="6.5" y="5" width="4" height="14" rx="1" fill="currentColor" stroke="none" />
      <rect x="13.5" y="5" width="4" height="14" rx="1" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function IconStop({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <rect x="6" y="6" width="12" height="12" rx="2" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function IconRefresh({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="M4.5 11a7.5 7.5 0 0 1 13-4.8L19.5 8" />
      <path d="M19.5 4v4h-4" />
      <path d="M19.5 13a7.5 7.5 0 0 1-13 4.8L4.5 16" />
    </svg>
  );
}

export function IconTrash({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="M4.5 7h15M9 7V4.5h6V7M7.5 7l.8 12.5h7.4L16.5 7" />
    </svg>
  );
}

export function IconRemoveList({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="M4 7h10M4 12h8M4 17h8M16 12l4 4M20 12l-4 4" />
    </svg>
  );
}

export function IconExternal({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="M14 4.5h5.5V10M19.5 4.5 11 13M18 14v4a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 4 18V7a1.5 1.5 0 0 1 1.5-1.5H10" />
    </svg>
  );
}

export function IconSearch({ size = 16, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <circle cx="11" cy="11" r="6.5" />
      <path d="m16 16 4 4" />
    </svg>
  );
}

export function IconChevron({ size = 16, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="m6.5 9.5 5.5 5.5 5.5-5.5" />
    </svg>
  );
}

export function IconCheck({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="m5 12.5 4.5 4.5 9.5-10" />
    </svg>
  );
}

export function IconAlert({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="M12 4 3.5 19h17Z" />
      <path d="M12 9.5v4.5M12 16.6h.01" />
    </svg>
  );
}

export function IconInfo({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M12 10.5v5.5M12 7.5h.01" />
    </svg>
  );
}

export function IconClose({ size = 16, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="M6 6l12 12M18 6 6 18" />
    </svg>
  );
}

export function IconArrowUp({ size = 14, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="m6.5 14 5.5-5.5 5.5 5.5" />
    </svg>
  );
}

export function IconArrowDown({ size = 14, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="m6.5 10 5.5 5.5 5.5-5.5" />
    </svg>
  );
}

export function IconVideo({ size = 14, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <rect x="3.5" y="6" width="12.5" height="12" rx="2" />
      <path d="m16 10 4.5-2.5v9L16 14Z" />
    </svg>
  );
}

export function IconAudio({ size = 14, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="M9 17.5a2.5 2.5 0 1 1-2.5-2.5c.9 0 1.8.4 2.5 1.1V6.5l10-2v10a2.5 2.5 0 1 1-2.5-2.5c.9 0 1.8.4 2.5 1.1" />
    </svg>
  );
}

export function IconArchive({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <rect x="3.5" y="4.5" width="17" height="4.5" rx="1" />
      <path d="M5 9v9a1.5 1.5 0 0 0 1.5 1.5h11A1.5 1.5 0 0 0 19 18V9M10 13h4" />
    </svg>
  );
}

export function IconBackup({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="M12 4.5v10M8 10.5l4 4 4-4M4.5 17.5v1.5a1 1 0 0 0 1 1h13a1 1 0 0 0 1-1v-1.5" />
    </svg>
  );
}

export function IconShield({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="M12 3.5 5 6.5v5c0 4.5 3 8 7 9.5 4-1.5 7-5 7-9.5v-5Z" />
      <path d="m9.5 12 1.8 1.8 3.6-3.8" />
    </svg>
  );
}

export function IconClock({ size = 14, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M12 7.5V12l3 2" />
    </svg>
  );
}

export function IconScissors({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <circle cx="6" cy="6" r="2.7" />
      <circle cx="6" cy="18" r="2.7" />
      <path d="M20 4.5 8.1 15.9M14.5 14.5 20 19.5M8.1 8.1 12 12" />
    </svg>
  );
}

export function IconChapters({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="M9 6h11M9 12h11M9 18h11" />
      <circle cx="4.5" cy="6" r="1.2" fill="currentColor" stroke="none" />
      <circle cx="4.5" cy="12" r="1.2" fill="currentColor" stroke="none" />
      <circle cx="4.5" cy="18" r="1.2" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function IconSubtitles({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <rect x="3" y="5" width="18" height="14" rx="2" />
      <path d="M7 13h4M13 13h4M7 16h10" />
    </svg>
  );
}

export function IconFileImport({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="M14 2.5H6a2 2 0 0 0-2 2v15a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8.5Z" />
      <path d="M14 2.5v6h6M12 18v-6M9 14.5l3-3 3 3" />
    </svg>
  );
}

export function IconSliders({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="M4 6h16M4 12h16M4 18h16" />
      <circle cx="9" cy="6" r="2" fill="var(--canvas, #151515)" />
      <circle cx="15" cy="12" r="2" fill="var(--canvas, #151515)" />
      <circle cx="10" cy="18" r="2" fill="var(--canvas, #151515)" />
    </svg>
  );
}

export function IconAutomation({ size = 18, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <circle cx="12" cy="12" r="2.2" />
      <path d="M16.2 7.8a6 6 0 0 1 0 8.4" />
      <path d="M7.8 16.2a6 6 0 0 1 0-8.4" />
      <path d="M19 5a10 10 0 0 1 0 14" />
      <path d="M5 19a10 10 0 0 1 0-14" />
    </svg>
  );
}

export function IconCalendar({ size = 16, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <rect x="3.5" y="5" width="17" height="15.5" rx="2" />
      <path d="M8 3v4M16 3v4M3.5 10h17" />
    </svg>
  );
}

export function IconPower({ size = 16, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="M12 3.5v7.5" />
      <path d="M7.2 6.8a7 7 0 1 0 9.6 0" />
    </svg>
  );
}

export function IconPlug({ size = 16, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="M9 3.5v4.5M15 3.5v4.5" />
      <path d="M7 8h10v3.5a5 5 0 0 1-10 0V8Z" />
      <path d="M12 16.5v4" />
    </svg>
  );
}

export function IconCopy({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <rect x="8.5" y="8.5" width="11" height="11" rx="2" />
      <path d="M5.5 15.5h-1a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" />
    </svg>
  );
}

export function IconPaste({ size = 16, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <rect x="5" y="5" width="14" height="16" rx="2.5" />
      <rect x="9" y="2.8" width="6" height="4.2" rx="1.2" />
      <path d="M12 10.5v6M9.4 14l2.6 2.6 2.6-2.6" />
    </svg>
  );
}

export function IconEdit({ size = 15, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="M15.5 4.5 19.5 8.5 9 19H5v-4L15.5 4.5Z" />
    </svg>
  );
}

export function IconStar({ size = 16, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <polygon points="12,3.5 14.8,9.1 21,10 16.5,14.4 17.6,20.5 12,17.6 6.4,20.5 7.5,14.4 3,10 9.2,9.1" />
    </svg>
  );
}

export function IconSend({ size = 16, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <path d="M21 3.5 10 14.5" />
      <polygon points="21,3.5 14.5,21 10,14.5 3.5,10" />
    </svg>
  );
}

/** Crisp winged folded-finch mark for small sizes (16px-32px, matches design/finch-mark-small.svg). */
export function FinchMarkSmall({ size = 32, ...rest }: IconProps) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 100 100"
      fill="none"
      aria-hidden="true"
      focusable="false"
      {...rest}
    >
      <polygon points="4,76 34,40 44,60 10,80" fill="#DC5610" />
      <polygon points="4,76 10,80 30,69 34,54" fill="#B03806" />
      <polygon points="29,61 59,59 28,96 25,90" fill="#DC5610" />
      <polygon points="28,96 59,59 47,76" fill="#B03806" />
      <polygon points="39,26 74,29 59,65 23,67 31,40" fill="#FF812D" />
      <polygon points="74,29 78,46 59,65" fill="#DC5610" />
      <polygon points="74,29 56,47 59,65" fill="#F46C18" />
      <polygon points="39,26 62,16 74,29 54,32" fill="#FF9644" />
      <polygon points="48,10 71,8 84,15 62,19 39,26" fill="#FF9644" />
      <polygon points="62,19 84,15 96,25 75,28 74,29" fill="#FF812D" />
      <polygon points="75,28 96,25 78,22" fill="#B03806" />
      <polygon points="25,65 58,58 68,34 40,46" fill="#9E2F04" />
      <polygon points="26,63 40,37 66,35 48,50" fill="#FFB26B" />
      <polygon points="34,47 40,37 66,35 48,46" fill="#FFE1C2" />
    </svg>
  );
}

export function IconFilm({ size = 19, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <rect x="3" y="4.5" width="18" height="15" rx="2.2" />
      <path d="M7.5 4.5v15M16.5 4.5v15M3 9.5h4.5M3 14.5h4.5M16.5 9.5H21M16.5 14.5H21" />
    </svg>
  );
}

export function IconPauseCircle({ size = 20, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <circle cx="12" cy="12" r="9.2" />
      <path d="M10 8.8v6.4M14 8.8v6.4" />
    </svg>
  );
}

export function IconPlayCircle({ size = 20, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <circle cx="12" cy="12" r="9.2" />
      <polygon points="10.2,8.8 15.8,12 10.2,15.2" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function IconWindow({ size = 19, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <rect x="3.5" y="4.5" width="17" height="15" rx="2.4" />
      <path d="M3.5 9.2h17" />
      <circle cx="6.6" cy="6.9" r="0.7" fill="currentColor" stroke="none" />
      <circle cx="9.4" cy="6.9" r="0.7" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function IconBroadcast({ size = 19, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <circle cx="12" cy="11" r="1.5" fill="currentColor" stroke="none" />
      <path d="M9.5 20.5 12 12.5l2.5 8M10.4 17.5h3.2" />
      <path d="M8.6 13.8a4.5 4.5 0 0 1 0-5.6M15.4 8.2a4.5 4.5 0 0 1 0 5.6" />
      <path d="M6 16.2a8 8 0 0 1 0-10.4M18 5.8a8 8 0 0 1 0 10.4" />
    </svg>
  );
}

export function IconClipboardSimple({ size = 19, ...props }: IconProps) {
  return (
    <svg {...baseProps(size, props)}>
      <rect x="5" y="5" width="14" height="16" rx="2.5" />
      <rect x="9" y="2.8" width="6" height="4.2" rx="1.2" />
    </svg>
  );
}

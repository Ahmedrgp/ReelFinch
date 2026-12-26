interface IllustrationProps {
  className?: string;
  size?: number;
}

/** Tactile papercraft folded-finch vignettes inspired by ReelFinch-study.png. */
export function FinchIdle({ className, size = 148 }: IllustrationProps) {
  return (
    <svg
      className={className}
      width={size}
      height={Math.round(size * 0.72)}
      viewBox="0 0 220 158"
      fill="none"
      aria-hidden="true"
    >
      {/* Stacked smoky translucent video frames */}
      <rect x="76" y="88" width="112" height="54" rx="8" fill="var(--frame-back)" stroke="var(--border-strong)" strokeWidth="1" />
      <rect x="64" y="78" width="112" height="54" rx="8" fill="var(--frame-mid)" stroke="var(--border-strong)" strokeWidth="1" />
      <rect x="52" y="68" width="112" height="54" rx="8" fill="var(--frame-front)" stroke="var(--border-strong)" strokeWidth="1.2" />
      <polygon points="102,86 102,106 120,96" fill="var(--text-primary)" fillOpacity="0.6" />

      {/* Perched folded origami finch */}
      <g className="finch-body">
        {/* Tail */}
        <polygon points="74,62 46,96 36,92 60,56" fill="#DC5610" />
        <polygon points="60,56 46,96 54,84" fill="#A93605" />
        {/* Legs */}
        <path d="M92 64 L90 73 L96 73 M102 64 L103 73 L109 73" stroke="#E06218" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" />
        {/* Body torso */}
        <polygon points="76,40 108,28 122,42 110,64 78,66" fill="#FF812D" />
        <polygon points="78,66 110,64 98,50 76,56" fill="#E86312" />
        {/* Folded charcoal wing */}
        <polygon points="78,44 103,46 66,70" fill="#2A2A2A" />
        <polygon points="78,44 92,48 66,70" fill="#3B3B3B" />
        {/* Head + beak */}
        <polygon points="102,22 122,20 130,32 108,34" fill="#FF9644" />
        <polygon points="122,26 138,30 124,33" fill="#E86312" />
        <circle cx="117" cy="27" r="2.6" fill="#111111" />
        <circle cx="116.2" cy="26.1" r="0.8" fill="#FFF6EB" />
      </g>
    </svg>
  );
}

export function FinchPreview({ className, size = 148 }: IllustrationProps) {
  return (
    <svg
      className={className}
      width={size}
      height={Math.round(size * 0.72)}
      viewBox="0 0 220 158"
      fill="none"
      aria-hidden="true"
    >
      {/* Soaring charcoal wing back */}
      <polygon points="88,52 38,24 58,64" fill="#262626" />
      <polygon points="88,52 52,40 58,64" fill="#3A3A3A" />
      {/* Tail */}
      <polygon points="62,76 22,94 34,80 60,68" fill="#DC5610" />
      <polygon points="62,76 30,96 42,84" fill="#A93605" />
      {/* Torso */}
      <polygon points="62,68 106,46 122,60 98,82 64,78" fill="#FF812D" />
      <polygon points="64,78 98,82 90,64" fill="#E86312" />
      {/* Head + beak */}
      <polygon points="102,42 124,42 132,54 114,58" fill="#FF9644" />
      <polygon points="126,50 140,56 124,58" fill="#D6520E" />
      <circle cx="121" cy="49" r="2.6" fill="#111111" />
      <circle cx="120.2" cy="48.1" r="0.8" fill="#FFF6EB" />
      {/* Video frame held in beak */}
      <g className="finch-card-float">
        <rect x="116" y="64" width="76" height="50" rx="7" transform="rotate(-7 154 89)" fill="var(--frame-front)" stroke="var(--border-strong)" strokeWidth="1.4" />
        <polygon points="148,80 148,98 164,89" transform="rotate(-7 154 89)" fill="var(--text-primary)" fillOpacity="0.82" />
      </g>
    </svg>
  );
}

export function FinchSaving({ className, size = 148 }: IllustrationProps) {
  return (
    <svg
      className={className}
      width={size}
      height={Math.round(size * 0.72)}
      viewBox="0 0 220 158"
      fill="none"
      aria-hidden="true"
    >
      {/* Matte dark tray back rim */}
      <rect x="58" y="96" width="124" height="44" rx="7" fill="#1F1F1F" stroke="var(--border-strong)" strokeWidth="1.2" />
      {/* Frame descending into tray */}
      <g className="finch-saving-frame">
        <rect x="96" y="66" width="72" height="48" rx="6" transform="rotate(6 132 90)" fill="var(--frame-front)" stroke="var(--border-strong)" strokeWidth="1.4" />
        <polygon points="126,82 126,98 140,90" transform="rotate(6 132 90)" fill="var(--text-primary)" fillOpacity="0.8" />
      </g>
      {/* Tray front lip */}
      <path d="M58 106 h124 v26 a8 8 0 0 1 -8 8 h-108 a8 8 0 0 1 -8 -8 z" fill="#2A2A2A" stroke="var(--border-strong)" strokeWidth="1.2" />
      {/* Finch guiding frame */}
      <polygon points="78,48 34,26 48,60" fill="#262626" />
      <polygon points="56,74 22,90 36,74 58,66" fill="#DC5610" />
      <polygon points="58,64 96,46 112,60 88,80 60,76" fill="#FF812D" />
      <path d="M84 80 L84 96 M94 78 L98 96" stroke="#E06218" strokeWidth="2.4" strokeLinecap="round" />
      <polygon points="94,44 114,44 122,56 106,60" fill="#FF9644" />
      <polygon points="116,54 129,63 114,62" fill="#D6520E" />
      <circle cx="111" cy="51" r="2.5" fill="#111111" />
      <circle cx="110.2" cy="50.1" r="0.8" fill="#FFF6EB" />
    </svg>
  );
}

export function FinchSaved({ className, size = 148 }: IllustrationProps) {
  return (
    <svg
      className={className}
      width={size}
      height={Math.round(size * 0.72)}
      viewBox="0 0 220 158"
      fill="none"
      aria-hidden="true"
    >
      {/* Matte dark tray */}
      <rect x="64" y="96" width="116" height="44" rx="7" fill="#1F1F1F" stroke="var(--border-strong)" strokeWidth="1.2" />
      {/* Settled verified frame inside tray */}
      <rect x="92" y="76" width="76" height="46" rx="6" fill="var(--frame-front)" stroke="var(--status-ok)" strokeWidth="1.5" />
      <path
        className="finch-saved-check"
        d="M117 100 L127 110 L145 90"
        stroke="var(--text-primary)"
        strokeWidth="4.2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      {/* Tray front lip */}
      <path d="M64 110 h116 v22 a8 8 0 0 1 -8 8 h-100 a8 8 0 0 1 -8 -8 z" fill="#2A2A2A" stroke="var(--border-strong)" strokeWidth="1.2" />
      {/* Calm perched finch */}
      <polygon points="72,72 44,104 36,98 60,64" fill="#DC5610" />
      <polygon points="60,64 44,104 54,88" fill="#A93605" />
      <path d="M84 82 L82 96 M94 82 L96 96" stroke="#E06218" strokeWidth="2.4" strokeLinecap="round" />
      <polygon points="64,52 94,40 108,56 96,82 68,82" fill="#FF812D" />
      <polygon points="68,82 96,82 88,66" fill="#E86312" />
      <polygon points="66,56 92,58 58,82" fill="#2B2B2B" />
      <polygon points="88,36 108,34 116,46 96,48" fill="#FF9644" />
      <polygon points="110,40 124,44 110,47" fill="#D6520E" />
      <circle cx="104" cy="40" r="2.4" fill="#111111" />
      <circle cx="103.3" cy="39.2" r="0.8" fill="#FFF6EB" />
    </svg>
  );
}

export function FinchError({ className, size = 148 }: IllustrationProps) {
  return (
    <svg
      className={className}
      width={size}
      height={Math.round(size * 0.72)}
      viewBox="0 0 220 158"
      fill="none"
      aria-hidden="true"
    >
      <rect x="74" y="76" width="108" height="58" rx="8" fill="var(--frame-mid)" stroke="var(--status-err)" strokeWidth="1.5" strokeDasharray="6 4" />
      <path d="M128 93 V108 M128 116 V117" stroke="var(--status-err)" strokeWidth="3.8" strokeLinecap="round" />
      <polygon points="68,66 42,96 34,90 56,58" fill="#DC5610" />
      <polygon points="60,48 88,38 102,52 90,74 64,74" fill="#FF812D" />
      <polygon points="64,52 86,54 54,74" fill="#2A2A2A" />
      <polygon points="84,34 102,32 109,44 92,46" fill="#FF9644" />
      <polygon points="104,39 116,44 103,45" fill="#D6520E" />
      <circle cx="99" cy="39" r="2.2" fill="#111111" />
    </svg>
  );
}

import { useId } from "react";

interface IllustrationProps {
  className?: string;
  size?: number;
}

interface BirdPoseProps {
  x: number;
  y: number;
  width: number;
  height: number;
  headRotateDeg?: number;
  bodyRotateDeg?: number;
  shortLegs?: boolean;
}

/** Shared folded origami finch sub-group (100x72 local box, foot baseline y=72). */
function OrigamiFinch({
  x,
  y,
  width,
  height,
  headRotateDeg = 0,
  bodyRotateDeg = 0,
  shortLegs = false,
}: BirdPoseProps) {
  const sx = width / 100;
  const sy = height / 72;
  const outer = `translate(${x}, ${y}) scale(${sx.toFixed(4)}, ${sy.toFixed(4)})`;
  const bodyTf = bodyRotateDeg !== 0 ? `rotate(${bodyRotateDeg} 58 46)` : undefined;
  const headTf = headRotateDeg !== 0 ? `rotate(${headRotateDeg} 74 21)` : undefined;
  const legsPath = shortLegs
    ? "M52 62 L51 71 L60 71 M63 61 L65 71 L74 71"
    : "M51 60 L49 71 L59 71 M63 59 L66 71 L75 71";

  return (
    <g transform={outer}>
      <g transform={bodyTf}>
        {/* Split folded tail */}
        <polygon points="0,70 28,43 56,50 30,57" fill="#DC5610" />
        <polygon points="0,70 30,57 20,56" fill="#B03806" />

        {/* Angular burnt-orange feet */}
        <path
          d={legsPath}
          stroke="#E06218"
          strokeWidth="2.1"
          strokeLinecap="round"
          strokeLinejoin="round"
        />

        {/* Faceted torso + warm underfold */}
        <polygon points="23,51 56,20 85,15 80,46 58,65" fill="#FF812D" />
        <polygon points="23,51 58,65 80,46 52,55" fill="#DC5610" />
        <polygon points="52,55 80,46 66,57 58,65" fill="#B03806" />

        {/* Folded charcoal wing with crisp leading crease for OLED/Graphite separation */}
        <polygon points="2,53 56,20 76,21 51,57" fill="#2A2A2A" />
        <polygon points="2,53 56,20 62,25 14,50" fill="#454545" />

        {/* Head, cheek, pointed beak, eye + warm glint */}
        <g transform={headTf}>
          <polygon points="56,20 67,3 82,2 90,13 76,22" fill="#FF9644" />
          <polygon points="76,22 90,13 86,30" fill="#FF812D" />
          <polygon points="89,12 100,16 89,19" fill="#E86312" />
          <circle cx="82" cy="13" r="2.7" fill="#111111" />
          <circle cx="81.1" cy="12.1" r="0.8" fill="#FFF6EB" />
        </g>
      </g>
    </g>
  );
}

/** Cell 1: Queue empty - origami finch perched on a hollow horizontal glass queue rail. */
export function FinchQueueEmpty({ className, size = 148 }: IllustrationProps) {
  const cls = className ? `rf-empty-illust ${className}` : "rf-empty-illust";
  return (
    <svg
      className={cls}
      width={size}
      height={Math.round(size * 0.72)}
      viewBox="0 0 220 158"
      fill="none"
      aria-hidden="true"
      focusable="false"
    >
      {/* Faint contact shadow */}
      <ellipse cx="104" cy="121" rx="74" ry="5.5" fill="var(--text-primary)" fillOpacity="0.09" />

      {/* Horizontal hollow glass queue rail (back lip, depth returns, front opening) */}
      <polygon
        points="43,86 171,86 164,90 36,90"
        fill="var(--frame-back)"
        stroke="var(--border-strong)"
        strokeWidth="1.1"
      />
      <polygon
        points="171,86 171,110 164,114 164,90"
        fill="var(--frame-mid)"
        stroke="var(--border-strong)"
        strokeWidth="1.1"
      />
      <polygon
        points="36,114 164,114 171,110 43,110"
        fill="var(--frame-back)"
        stroke="var(--border-strong)"
        strokeWidth="1"
      />
      <rect
        x="36"
        y="90"
        width="128"
        height="24"
        rx="2.5"
        fill="var(--frame-front)"
        stroke="var(--border-strong)"
        strokeWidth="1.3"
      />
      {/* Subtle diagonal glass sheen + upper bevel */}
      <polygon points="48,91 74,91 60,113 38,113" fill="var(--text-primary)" fillOpacity="0.06" />
      <line x1="39" y1="91.2" x2="161" y2="91.2" stroke="var(--text-primary)" strokeOpacity="0.22" strokeWidth="1" />

      {/* Two thin slanted flow marks beside the open slot */}
      <path
        d="M180 94 H198 M179 103 H196"
        stroke="var(--text-primary)"
        strokeOpacity="0.58"
        strokeWidth="2.1"
        strokeLinecap="round"
      />

      {/* Bird perched calmly on left end of rail */}
      <OrigamiFinch x={8} y={32} width={92} height={56} shortLegs />
    </svg>
  );
}

/** Cell 2: Library empty - upright origami finch beside a frosted glass folder pocket with 3 staggered video panes. */
export function FinchLibraryEmpty({ className, size = 148 }: IllustrationProps) {
  const cls = className ? `rf-empty-illust ${className}` : "rf-empty-illust";
  return (
    <svg
      className={cls}
      width={size}
      height={Math.round(size * 0.72)}
      viewBox="0 0 220 158"
      fill="none"
      aria-hidden="true"
      focusable="false"
    >
      <ellipse cx="110" cy="131" rx="84" ry="6" fill="var(--text-primary)" fillOpacity="0.09" />

      {/* Three staggered tilted glass panes fanned behind the folder lip */}
      <polygon
        points="119,43 189,37 199,88 126,95"
        fill="var(--frame-back)"
        stroke="var(--border-strong)"
        strokeWidth="1.1"
      />
      <polygon
        points="115,50 183,46 191,95 121,99"
        fill="var(--frame-mid)"
        stroke="var(--border-strong)"
        strokeWidth="1.1"
      />
      <polygon
        points="110,56 178,56 184,102 114,102"
        fill="var(--frame-front)"
        stroke="var(--border-strong)"
        strokeWidth="1.2"
      />
      {/* Crisp upright play triangle centered on front pane */}
      <polygon points="143,69 143,85 157,77" fill="var(--text-primary)" fillOpacity="0.64" />

      {/* Folded translucent folder pocket with crisp notch */}
      <path
        d="M96 125 V86 H132 L138 92 H169 L177 79 H201 L189 125 Z"
        fill="var(--frame-front)"
        stroke="var(--border-strong)"
        strokeWidth="1.3"
        strokeLinejoin="round"
      />
      <polygon
        points="100,88 126,88 112,123 98,123"
        fill="var(--text-primary)"
        fillOpacity="0.07"
      />
      <path
        d="M98 87.5 H131.5 L137.5 93.5 H169.5 L177.5 80.5 H199"
        stroke="var(--text-primary)"
        strokeOpacity="0.22"
        strokeWidth="1"
        strokeLinejoin="round"
      />

      {/* Upright origami finch standing beside the folder */}
      <OrigamiFinch x={9} y={54} width={87} height={72} />
    </svg>
  );
}

/** Cell 3: Search ready - origami finch leaning toward a frosted glass magnifying lens framing a video clip. */
export function FinchSearchReady({ className, size = 148 }: IllustrationProps) {
  const uid = useId().replace(/:/g, "");
  const clipId = `rf-lens-clip-${uid}`;
  const cls = className ? `rf-empty-illust ${className}` : "rf-empty-illust";
  return (
    <svg
      className={cls}
      width={size}
      height={Math.round(size * 0.72)}
      viewBox="0 0 220 158"
      fill="none"
      aria-hidden="true"
      focusable="false"
    >
      <defs>
        <clipPath id={clipId}>
          <circle cx="148" cy="72" r="35.5" />
        </clipPath>
      </defs>

      <ellipse cx="110" cy="128" rx="86" ry="5.5" fill="var(--text-primary)" fillOpacity="0.09" />

      {/* Faceted diagonal magnifying glass handle behind rim */}
      <polygon
        points="174,97 182,89 209,115 201,123"
        fill="var(--frame-mid)"
        stroke="var(--border-strong)"
        strokeWidth="1.2"
        strokeLinejoin="round"
      />
      <polygon
        points="178,93 182,89 209,115 205,119"
        fill="var(--text-primary)"
        fillOpacity="0.1"
      />

      {/* Outer beveled rim & inner frosted glass lens */}
      <circle
        cx="148"
        cy="72"
        r="39"
        fill="var(--frame-back)"
        stroke="var(--border-strong)"
        strokeWidth="1.4"
      />
      <circle
        cx="148"
        cy="72"
        r="36"
        fill="var(--frame-front)"
        stroke="var(--border-strong)"
        strokeWidth="1.1"
      />

      {/* Inner video frame + play triangle + single curved glass glint */}
      <g clipPath={`url(#${clipId})`}>
        <polygon points="116,40 152,36 126,96 112,84" fill="var(--text-primary)" fillOpacity="0.07" />
        <rect
          x="127"
          y="57"
          width="42"
          height="30"
          rx="4"
          fill="var(--frame-mid)"
          stroke="var(--border-strong)"
          strokeWidth="1.2"
        />
        <polygon points="144,65 144,79 156,72" fill="var(--text-primary)" fillOpacity="0.68" />
        <path
          d="M124 55 A28 28 0 0 1 151 42"
          stroke="var(--text-primary)"
          strokeOpacity="0.28"
          strokeWidth="1.6"
          strokeLinecap="round"
        />
      </g>

      {/* Leaning bird eye-level with lens, beak touching left rim */}
      <OrigamiFinch x={8} y={56} width={102} height={66} />
    </svg>
  );
}

/** Cell 4: Search no results - curious origami finch tilting head gently toward an empty frosted glass tile. */
export function FinchSearchEmpty({ className, size = 148 }: IllustrationProps) {
  const cls = className ? `rf-empty-illust ${className}` : "rf-empty-illust";
  return (
    <svg
      className={cls}
      width={size}
      height={Math.round(size * 0.72)}
      viewBox="0 0 220 158"
      fill="none"
      aria-hidden="true"
      focusable="false"
    >
      <ellipse cx="110" cy="121" rx="86" ry="5.5" fill="var(--text-primary)" fillOpacity="0.09" />

      {/* Low chamfered frosted tile (114,78)-(202,114) */}
      <polygon
        points="118,78 198,78 202,82 202,110 198,114 118,114 114,110 114,82"
        fill="var(--frame-front)"
        stroke="var(--border-strong)"
        strokeWidth="1.3"
        strokeLinejoin="round"
      />
      <polygon points="122,79 148,79 134,113 116,113" fill="var(--text-primary)" fillOpacity="0.06" />
      <line x1="119" y1="79.5" x2="197" y2="79.5" stroke="var(--text-primary)" strokeOpacity="0.22" strokeWidth="1" />

      {/* Single calm empty ring centered in tile */}
      <circle
        cx="158"
        cy="96"
        r="10"
        stroke="var(--text-primary)"
        strokeOpacity="0.55"
        strokeWidth="1.8"
      />

      {/* Bird tilting head 18 deg clockwise toward the tile */}
      <OrigamiFinch x={11} y={48} width={100} height={66} headRotateDeg={18} />
    </svg>
  );
}

/** Cell 5: Channels empty - origami finch perched atop a frosted broadcast card with antenna mast & signal arcs. */
export function FinchChannelsEmpty({ className, size = 148 }: IllustrationProps) {
  const cls = className ? `rf-empty-illust ${className}` : "rf-empty-illust";
  return (
    <svg
      className={cls}
      width={size}
      height={Math.round(size * 0.72)}
      viewBox="0 0 220 158"
      fill="none"
      aria-hidden="true"
      focusable="false"
    >
      <ellipse cx="117" cy="152" rx="60" ry="4.5" fill="var(--text-primary)" fillOpacity="0.09" />

      {/* Tall smoky beveled broadcast card (65,64)-(169,149) */}
      <polygon
        points="69,64 165,64 169,68 169,145 165,149 69,149 65,145 65,68"
        fill="var(--frame-front)"
        stroke="var(--border-strong)"
        strokeWidth="1.3"
        strokeLinejoin="round"
      />
      <polygon points="73,65 109,65 82,148 67,148" fill="var(--text-primary)" fillOpacity="0.06" />
      <line x1="70" y1="65.5" x2="164" y2="65.5" stroke="var(--text-primary)" strokeOpacity="0.22" strokeWidth="1" />

      {/* Broadcast lattice mast, diagonal braces, node r=4, and 3 mirrored signal arcs */}
      <path
        d="M100 143 L117 94 L134 143"
        stroke="var(--text-primary)"
        strokeOpacity="0.62"
        strokeWidth="1.8"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path
        d="M107 123 L124 115 M127 123 L110 115 M104 134 H130"
        stroke="var(--text-primary)"
        strokeOpacity="0.48"
        strokeWidth="1.4"
        strokeLinecap="round"
      />
      <circle cx="117" cy="94" r="4" fill="var(--text-primary)" fillOpacity="0.72" />

      {/* Mirrored broadcast arcs at radii 12, 20, 28 */}
      <g
        stroke="var(--text-primary)"
        strokeOpacity="0.54"
        strokeWidth="1.6"
        strokeLinecap="round"
      >
        <path d="M108.5 85.5 A12 12 0 0 0 108.5 102.5" />
        <path d="M125.5 85.5 A12 12 0 0 1 125.5 102.5" />
        <path d="M102.8 79.8 A20 20 0 0 0 102.8 108.2" />
        <path d="M131.2 79.8 A20 20 0 0 1 131.2 108.2" />
        <path d="M97.2 74.2 A28 28 0 0 0 97.2 113.8" />
        <path d="M136.8 74.2 A28 28 0 0 1 136.8 113.8" />
      </g>

      {/* Bird perched on upper-left rim of card */}
      <OrigamiFinch x={39} y={12} width={88} height={54} shortLegs />
    </svg>
  );
}

/** Cell 6: Schedules empty - origami finch resting beside a frosted glass calendar tile with minimalist clock face. */
export function FinchSchedulesEmpty({ className, size = 148 }: IllustrationProps) {
  const cls = className ? `rf-empty-illust ${className}` : "rf-empty-illust";
  return (
    <svg
      className={cls}
      width={size}
      height={Math.round(size * 0.72)}
      viewBox="0 0 220 158"
      fill="none"
      aria-hidden="true"
      focusable="false"
    >
      <ellipse cx="110" cy="133" rx="84" ry="5.5" fill="var(--text-primary)" fillOpacity="0.09" />

      {/* Calendar body (103,39)-(202,128) */}
      <rect
        x="103"
        y="39"
        width="99"
        height="89"
        rx="6"
        fill="var(--frame-front)"
        stroke="var(--border-strong)"
        strokeWidth="1.3"
      />
      {/* Calendar header band + diagonal sheen */}
      <path
        d="M103 45 a6 6 0 0 1 6 -6 h87 a6 6 0 0 1 6 6 v14 h-99 z"
        fill="var(--frame-mid)"
      />
      <line x1="103" y1="59" x2="202" y2="59" stroke="var(--border-strong)" strokeWidth="1.2" />
      <polygon points="112,40 144,40 120,127 104,127" fill="var(--text-primary)" fillOpacity="0.06" />

      {/* Two hanging binder tabs at x=127 and x=175 */}
      <rect
        x="122"
        y="30"
        width="10"
        height="20"
        rx="3"
        fill="var(--frame-back)"
        stroke="var(--border-strong)"
        strokeWidth="1.2"
      />
      <rect
        x="170"
        y="30"
        width="10"
        height="20"
        rx="3"
        fill="var(--frame-back)"
        stroke="var(--border-strong)"
        strokeWidth="1.2"
      />

      {/* Minimalist analog clock (center 152,93, r=27, zero digits) */}
      <circle
        cx="152"
        cy="93"
        r="27"
        fill="var(--frame-back)"
        stroke="var(--text-primary)"
        strokeOpacity="0.56"
        strokeWidth="1.7"
      />
      <path
        d="M152 93 L139 85 M152 93 L168 80"
        stroke="var(--text-primary)"
        strokeOpacity="0.72"
        strokeWidth="2.1"
        strokeLinecap="round"
      />
      <circle cx="152" cy="93" r="2.6" fill="var(--text-primary)" fillOpacity="0.8" />

      {/* Resting origami finch beside calendar */}
      <OrigamiFinch x={9} y={62} width={90} height={66} />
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
      focusable="false"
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
      focusable="false"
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
      focusable="false"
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
      {/* Perched finch */}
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
      focusable="false"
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

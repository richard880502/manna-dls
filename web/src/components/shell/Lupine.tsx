// An original, simple lupine cluster: purple, blue and pink flower spikes over green leaves. It is
// only decoration (aria-hidden); the colours come from tokens.css through the classes in shell.css.

interface SpikeSpec {
  x: number;
  top: number;
  tilt: number;
  tone: "purple" | "blue" | "pink";
  /** A lighter, second-row spike. */
  soft?: boolean;
}

const SPIKES: readonly SpikeSpec[] = [
  { x: 22, top: 40, tilt: -6, tone: "blue", soft: true },
  { x: 78, top: 38, tilt: 6, tone: "pink", soft: true },
  { x: 34, top: 22, tilt: -3, tone: "blue" },
  { x: 66, top: 26, tilt: 3, tone: "pink" },
  { x: 50, top: 8, tilt: 0, tone: "purple" },
];

const BASE = 84;
const STEP = 5.2;

/** One spike: a stem and pairs of small petals that grow wider toward the bottom. */
function Spike({ x, top, tilt, tone, soft }: SpikeSpec) {
  const count = Math.floor((BASE - top) / STEP);
  return (
    <g transform={`rotate(${tilt} ${x} ${BASE})`} className={`lupine-spike is-${tone}${soft ? " is-soft" : ""}`}>
      <line x1={x} y1={BASE + 6} x2={x} y2={top} className="lupine-stem" />
      {Array.from({ length: count }, (_, i) => {
        const y = top + i * STEP + 2;
        const w = 1.6 + (i / count) * 3.6;
        return (
          <g key={i}>
            <ellipse cx={x - w * 0.7} cy={y} rx={w} ry={2.3} transform={`rotate(-28 ${x - w * 0.7} ${y})`} className="lupine-petal" />
            <ellipse cx={x + w * 0.7} cy={y} rx={w} ry={2.3} transform={`rotate(28 ${x + w * 0.7} ${y})`} className="lupine-petal" />
          </g>
        );
      })}
    </g>
  );
}

/** A palmate leaf: narrow leaflets fanned out from one point. */
function Leaf({ x, y, turn, size }: { x: number; y: number; turn: number; size: number }) {
  return (
    <g transform={`translate(${x} ${y}) rotate(${turn}) scale(${size})`} className="lupine-leaf">
      {[-60, -30, 0, 30, 60].map((angle) => (
        <ellipse key={angle} cx={0} cy={-11} rx={2.6} ry={11} transform={`rotate(${angle})`} />
      ))}
    </g>
  );
}

export function Lupine({ className }: { className?: string }) {
  return (
    <svg
      className={`lupine${className ? ` ${className}` : ""}`}
      viewBox="0 0 100 100"
      aria-hidden="true"
      focusable="false"
    >
      <Leaf x={28} y={96} turn={-24} size={0.95} />
      <Leaf x={72} y={96} turn={24} size={0.95} />
      <Leaf x={50} y={98} turn={0} size={1.05} />
      {SPIKES.map((spike) => (
        <Spike key={spike.x} {...spike} />
      ))}
    </svg>
  );
}

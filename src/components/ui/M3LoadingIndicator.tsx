import { useEffect, useRef, useState } from "react";

export interface M3LoadingIndicatorProps {
  size?: "lg" | "md" | "compact";
  sizePx?: number;
  contained?: boolean;
  label?: string;
  layout?: "row" | "column";
  className?: string;
}

interface Pt {
  x: number;
  y: number;
}

const SAMPLE_COUNT = 96;
const CX = 24;
const CY = 24;
// Active shape fills the inner 38dp box inside the 48dp outer container (ratio 38/48).
const SHAPE_RADIUS = 19;
const MS_PER_SHAPE = 650;
// Continuous clockwise drift (~77.2 deg/s => full turn in ~4.66s).
const GLOBAL_ROTATION_DEG_PER_SEC = 77.2;

// Underdamped M3 Expressive spring: dampingRatio = 0.6, stiffness = 200 (normalized mass = 1).
const SPRING_STIFFNESS = 200;
const SPRING_DAMPING_RATIO = 0.6;
const OMEGA_N = Math.sqrt(SPRING_STIFFNESS);
const OMEGA_D = OMEGA_N * Math.sqrt(1 - SPRING_DAMPING_RATIO * SPRING_DAMPING_RATIO);
const SPRING_DECAY = SPRING_DAMPING_RATIO * OMEGA_N;
const SPRING_B = SPRING_DECAY / OMEGA_D;

function expressiveSpring(tSec: number): number {
  if (tSec <= 0) return 0;
  if (tSec >= 0.85) return 1;
  const env = Math.exp(-SPRING_DECAY * tSec);
  return 1 - env * (Math.cos(OMEGA_D * tSec) + SPRING_B * Math.sin(OMEGA_D * tSec));
}

function rotatePt(p: Pt, rad: number): Pt {
  const c = Math.cos(rad);
  const s = Math.sin(rad);
  return { x: p.x * c - p.y * s, y: p.x * s + p.y * c };
}

function dist(a: Pt, b: Pt): number {
  return Math.hypot(b.x - a.x, b.y - a.y);
}

function buildRoundedPolygonPolyline(
  vertices: Pt[],
  cornerRadii: number | number[],
  cornerSegments = 8,
): Pt[] {
  const n = vertices.length;
  const out: Pt[] = [];

  for (let i = 0; i < n; i++) {
    const prev = vertices[(i - 1 + n) % n];
    const curr = vertices[i];
    const next = vertices[(i + 1) % n];

    const v1x = prev.x - curr.x;
    const v1y = prev.y - curr.y;
    const v2x = next.x - curr.x;
    const v2y = next.y - curr.y;
    const l1 = Math.hypot(v1x, v1y);
    const l2 = Math.hypot(v2x, v2y);

    if (l1 < 1e-6 || l2 < 1e-6) {
      out.push(curr);
      continue;
    }

    const rRaw = Array.isArray(cornerRadii) ? cornerRadii[i] : cornerRadii;
    // Clamp fillet tangent offset to at most 48% of either adjacent edge to prevent overlap.
    const maxOffset = Math.min(l1, l2) * 0.48;
    const offset = Math.min(Math.max(0, rRaw), maxOffset);

    const pStart: Pt = {
      x: curr.x + (v1x / l1) * offset,
      y: curr.y + (v1y / l1) * offset,
    };
    const pEnd: Pt = {
      x: curr.x + (v2x / l2) * offset,
      y: curr.y + (v2y / l2) * offset,
    };

    for (let s = 0; s <= cornerSegments; s++) {
      const t = s / cornerSegments;
      const mt = 1 - t;
      out.push({
        x: mt * mt * pStart.x + 2 * mt * t * curr.x + t * t * pEnd.x,
        y: mt * mt * pStart.y + 2 * mt * t * curr.y + t * t * pEnd.y,
      });
    }
  }

  return out;
}

function buildStarPolygon(
  points: number,
  outerR: number,
  innerR: number,
  outerRounding: number,
  innerRounding: number,
  startAngle = -Math.PI / 2,
): Pt[] {
  const verts: Pt[] = [];
  const radii: number[] = [];
  const total = points * 2;
  for (let i = 0; i < total; i++) {
    const angle = startAngle + (i / total) * Math.PI * 2;
    const isOuter = i % 2 === 0;
    const r = isOuter ? outerR : innerR;
    verts.push({ x: r * Math.cos(angle), y: r * Math.sin(angle) });
    radii.push(isOuter ? outerRounding : innerRounding);
  }
  return buildRoundedPolygonPolyline(verts, radii, 8);
}

function buildRegularPolygon(sides: number, radius: number, rounding: number, startAngle = -Math.PI / 2): Pt[] {
  const verts: Pt[] = [];
  for (let i = 0; i < sides; i++) {
    const angle = startAngle + (i / sides) * Math.PI * 2;
    verts.push({ x: radius * Math.cos(angle), y: radius * Math.sin(angle) });
  }
  return buildRoundedPolygonPolyline(verts, rounding, 10);
}

function buildPillPolyline(halfStraight: number, radius: number, rotRad: number): Pt[] {
  const pts: Pt[] = [];
  const arcSteps = 24;
  // Right semicircle (-pi/2 -> +pi/2)
  for (let i = 0; i <= arcSteps; i++) {
    const a = -Math.PI / 2 + (i / arcSteps) * Math.PI;
    pts.push(rotatePt({ x: halfStraight + radius * Math.cos(a), y: radius * Math.sin(a) }, rotRad));
  }
  // Left semicircle (+pi/2 -> +3pi/2)
  for (let i = 0; i <= arcSteps; i++) {
    const a = Math.PI / 2 + (i / arcSteps) * Math.PI;
    pts.push(rotatePt({ x: -halfStraight + radius * Math.cos(a), y: radius * Math.sin(a) }, rotRad));
  }
  return pts;
}

function buildOvalPolyline(rx: number, ry: number, rotRad: number): Pt[] {
  const pts: Pt[] = [];
  const count = 96;
  for (let i = 0; i < count; i++) {
    const a = (i / count) * Math.PI * 2;
    pts.push(rotatePt({ x: rx * Math.cos(a), y: ry * Math.sin(a) }, rotRad));
  }
  return pts;
}

function resampleAndAlign(polyline: Pt[], targetCount: number): Float32Array {
  const n = polyline.length;
  const cumLen = new Float64Array(n + 1);
  for (let i = 0; i < n; i++) {
    cumLen[i + 1] = cumLen[i] + dist(polyline[i], polyline[(i + 1) % n]);
  }
  const totalLen = cumLen[n];
  if (totalLen < 1e-6) {
    return new Float32Array(targetCount * 2);
  }

  const resampled: Pt[] = [];
  let seg = 0;
  for (let i = 0; i < targetCount; i++) {
    const target = (i / targetCount) * totalLen;
    while (seg < n - 1 && cumLen[seg + 1] < target) {
      seg++;
    }
    const segLen = Math.max(1e-9, cumLen[seg + 1] - cumLen[seg]);
    const localT = (target - cumLen[seg]) / segLen;
    const a = polyline[seg];
    const b = polyline[(seg + 1) % n];
    resampled.push({
      x: a.x + (b.x - a.x) * localT,
      y: a.y + (b.y - a.y) * localT,
    });
  }

  // Normalize max radius to 1.0 so every shape fills the exact 38/48 visual envelope.
  let maxR = 0;
  for (const p of resampled) {
    const r = Math.hypot(p.x, p.y);
    if (r > maxR) maxR = r;
  }
  const scale = maxR > 1e-6 ? 1 / maxR : 1;

  // Align starting index to angle closest to 0 (positive X axis) to avoid morph twist.
  let bestIdx = 0;
  let bestAbsAngle = Infinity;
  for (let i = 0; i < targetCount; i++) {
    const ang = Math.abs(Math.atan2(resampled[i].y, resampled[i].x));
    if (ang < bestAbsAngle) {
      bestAbsAngle = ang;
      bestIdx = i;
    }
  }

  const packed = new Float32Array(targetCount * 2);
  for (let i = 0; i < targetCount; i++) {
    const p = resampled[(bestIdx + i) % targetCount];
    packed[i * 2] = p.x * scale;
    packed[i * 2 + 1] = p.y * scale;
  }
  return packed;
}

// Official 7-shape M3 Expressive sequence:
// SoftBurst -> Cookie9Sided -> Pentagon -> Pill -> Sunny -> Cookie4Sided -> Oval
const SHAPE_SEQUENCE: Float32Array[] = [
  resampleAndAlign(buildStarPolygon(10, 1.0, 0.72, 0.14, 0.16), SAMPLE_COUNT),
  resampleAndAlign(buildStarPolygon(9, 1.0, 0.86, 0.22, 0.18), SAMPLE_COUNT),
  resampleAndAlign(buildRegularPolygon(5, 1.0, 0.34, -Math.PI / 2), SAMPLE_COUNT),
  resampleAndAlign(buildPillPolyline(0.28, 0.72, -Math.PI / 4), SAMPLE_COUNT),
  resampleAndAlign(buildStarPolygon(8, 1.0, 0.78, 0.22, 0.2), SAMPLE_COUNT),
  resampleAndAlign(buildStarPolygon(4, 1.0, 0.78, 0.36, 0.26, -Math.PI / 4), SAMPLE_COUNT),
  resampleAndAlign(buildOvalPolyline(1.0, 0.64, -Math.PI / 4), SAMPLE_COUNT),
];

// Static 7-sided cookie fallback for prefers-reduced-motion: reduce.
const STATIC_COOKIE_7: Float32Array = resampleAndAlign(
  buildStarPolygon(7, 1.0, 0.85, 0.24, 0.2),
  SAMPLE_COUNT,
);

function buildSmoothSvgPath(a: Float32Array, b: Float32Array, t: number): string {
  const n = SAMPLE_COUNT;
  const xs = new Float64Array(n);
  const ys = new Float64Array(n);
  for (let i = 0; i < n; i++) {
    const ix = i * 2;
    xs[i] = CX + (a[ix] + (b[ix] - a[ix]) * t) * SHAPE_RADIUS;
    ys[i] = CY + (a[ix + 1] + (b[ix + 1] - a[ix + 1]) * t) * SHAPE_RADIUS;
  }

  const last = n - 1;
  const startX = (xs[last] + xs[0]) * 0.5;
  const startY = (ys[last] + ys[0]) * 0.5;
  let d = `M${startX.toFixed(2)} ${startY.toFixed(2)}`;
  for (let i = 0; i < n; i++) {
    const next = (i + 1) % n;
    const midX = (xs[i] + xs[next]) * 0.5;
    const midY = (ys[i] + ys[next]) * 0.5;
    d += `Q${xs[i].toFixed(2)} ${ys[i].toFixed(2)} ${midX.toFixed(2)} ${midY.toFixed(2)}`;
  }
  return `${d}Z`;
}

const INITIAL_PATH = buildSmoothSvgPath(SHAPE_SEQUENCE[0], SHAPE_SEQUENCE[0], 0);
const REDUCED_PATH = buildSmoothSvgPath(STATIC_COOKIE_7, STATIC_COOKIE_7, 0);

export function M3LoadingIndicator({
  size = "lg",
  sizePx,
  contained = true,
  label,
  layout = "row",
  className = "",
}: M3LoadingIndicatorProps) {
  const [reducedMotion, setReducedMotion] = useState<boolean>(() => {
    if (typeof window === "undefined" || !window.matchMedia) return false;
    return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  });

  const pathRef = useRef<SVGPathElement | null>(null);
  const groupRef = useRef<SVGGElement | null>(null);

  useEffect(() => {
    if (typeof window === "undefined" || !window.matchMedia) return;
    const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
    const onChange = () => setReducedMotion(mq.matches);
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);

  useEffect(() => {
    const pathEl = pathRef.current;
    const groupEl = groupRef.current;
    if (!pathEl || !groupEl) return;

    if (reducedMotion) {
      pathEl.setAttribute("d", REDUCED_PATH);
      groupEl.setAttribute("transform", `rotate(0 ${CX} ${CY})`);
      return;
    }

    let rafId = 0;
    const start = performance.now();
    const totalShapes = SHAPE_SEQUENCE.length;

    const tick = (now: number) => {
      // The first frame timestamp can predate the effect that requested it.
      const elapsedMs = Math.max(0, now - start);
      const stepFloat = elapsedMs / MS_PER_SHAPE;
      const stepIndex = Math.floor(stepFloat);
      const localSec = (elapsedMs - stepIndex * MS_PER_SHAPE) / 1000;
      const springT = expressiveSpring(localSec);

      const idxA = stepIndex % totalShapes;
      const idxB = (stepIndex + 1) % totalShapes;
      pathEl.setAttribute("d", buildSmoothSvgPath(SHAPE_SEQUENCE[idxA], SHAPE_SEQUENCE[idxB], springT));

      const stepRotDeg = stepIndex * 90 + springT * 90;
      const globalRotDeg = (elapsedMs / 1000) * GLOBAL_ROTATION_DEG_PER_SEC;
      const totalRotDeg = (stepRotDeg + globalRotDeg) % 360;
      groupEl.setAttribute("transform", `rotate(${totalRotDeg.toFixed(2)} ${CX} ${CY})`);

      rafId = requestAnimationFrame(tick);
    };

    rafId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafId);
  }, [reducedMotion]);

  const outerPx =
    typeof sizePx === "number"
      ? Math.max(24, Math.min(240, Math.round(sizePx)))
      : size === "lg"
        ? 48
        : size === "md"
          ? 38
          : 24;

  return (
    <div
      className={`m3-loading m3-loading--${layout} m3-loading--${size}${className ? ` ${className}` : ""}`}
      role="progressbar"
      aria-busy="true"
      aria-label={label ?? "Loading"}
    >
      <div
        className={`m3-loading__badge${contained ? " is-contained" : " is-uncontained"}`}
        style={{ width: `${outerPx}px`, height: `${outerPx}px` }}
        aria-hidden="true"
      >
        <svg
          width={outerPx}
          height={outerPx}
          viewBox="0 0 48 48"
          className="m3-loading__svg"
        >
          <g ref={groupRef} transform={`rotate(0 ${CX} ${CY})`}>
            <path
              ref={pathRef}
              d={reducedMotion ? REDUCED_PATH : INITIAL_PATH}
              fill="currentColor"
            />
          </g>
        </svg>
      </div>
      {label && <span className="m3-loading__label">{label}</span>}
    </div>
  );
}

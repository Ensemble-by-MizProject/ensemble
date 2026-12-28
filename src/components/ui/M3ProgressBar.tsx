import { useEffect, useRef, useState } from "react";

export interface M3ProgressBarProps {
  variant?: "linear" | "circular";
  styleMode?: "flat" | "wavy";
  thickness?: 4 | 8;
  value?: number;
  label?: string;
  showPercentage?: boolean;
  size?: number;
  className?: string;
}

const DEFAULT_LINEAR_WIDTH = 280;
const LINEAR_WAVE_AMPLITUDE = 3;
const LINEAR_DETERMINATE_WAVELENGTH = 40;
const LINEAR_INDETERMINATE_WAVELENGTH = 20;
const CIRCULAR_WAVE_AMPLITUDE_AT_48 = 1.6;
const CIRCULAR_WAVELENGTH_AT_48 = 15;
const EDGE_GAP = 4;
const STOP_INDICATOR_RADIUS = 2;
const LINEAR_INDET_CYCLE_MS = 1800;

function sampleCubicBezier(p1x: number, p1y: number, p2x: number, p2y: number, x: number): number {
  if (x <= 0) return 0;
  if (x >= 1) return 1;
  // Binary search t for cubic-bezier x(t) = x (10 iterations gives <0.001 accuracy).
  let lo = 0;
  let hi = 1;
  for (let i = 0; i < 12; i++) {
    const mid = (lo + hi) * 0.5;
    const mt = 1 - mid;
    const bx = 3 * mt * mt * mid * p1x + 3 * mt * mid * mid * p2x + mid * mid * mid;
    if (bx < x) lo = mid;
    else hi = mid;
  }
  const t = (lo + hi) * 0.5;
  const mt = 1 - t;
  return 3 * mt * mt * t * p1y + 3 * mt * t * t * p2y + t * t * t;
}

function segmentProgress(elapsedMs: number, delayMs: number, durationMs: number): number {
  return Math.max(0, Math.min(1, (elapsedMs - delayMs) / durationMs));
}

function computeDeterminateWaveAmp(progressFraction: number, baseAmp: number): number {
  // Smoothly dampen wave amplitude near 0% and 100% per M3 Expressive guidelines.
  if (progressFraction <= 0.005 || progressFraction >= 0.995) return 0;
  const rampIn = Math.min(1, progressFraction / 0.08);
  const rampOut = Math.min(1, (1 - progressFraction) / 0.05);
  return baseAmp * Math.min(rampIn, rampOut);
}

function buildWavyLinearPath(
  xStart: number,
  xEnd: number,
  midY: number,
  amplitude: number,
  wavelength: number,
  phaseRad: number,
): string {
  const len = xEnd - xStart;
  if (len <= 0.5) return "";
  if (amplitude <= 0.05 || len <= 2) {
    return `M${xStart.toFixed(2)} ${midY.toFixed(2)}L${xEnd.toFixed(2)} ${midY.toFixed(2)}`;
  }
  const step = 1.5;
  const k = (Math.PI * 2) / wavelength;
  let d = "";
  let first = true;
  for (let x = xStart; x <= xEnd; x += step) {
    const y = midY + amplitude * Math.sin(k * x - phaseRad);
    d += `${first ? "M" : "L"}${x.toFixed(2)} ${y.toFixed(2)}`;
    first = false;
  }
  const endY = midY + amplitude * Math.sin(k * xEnd - phaseRad);
  d += `L${xEnd.toFixed(2)} ${endY.toFixed(2)}`;
  return d;
}

function buildCircularArcPath(
  cx: number,
  cy: number,
  r: number,
  startAngle: number,
  sweepAngle: number,
): string {
  if (sweepAngle <= 0.001) return "";
  if (sweepAngle >= Math.PI * 2 - 0.002) {
    const topX = cx + r * Math.cos(startAngle);
    const topY = cy + r * Math.sin(startAngle);
    const botX = cx + r * Math.cos(startAngle + Math.PI);
    const botY = cy + r * Math.sin(startAngle + Math.PI);
    return `M${topX.toFixed(2)} ${topY.toFixed(2)}A${r.toFixed(2)} ${r.toFixed(2)} 0 1 1 ${botX.toFixed(2)} ${botY.toFixed(2)}A${r.toFixed(2)} ${r.toFixed(2)} 0 1 1 ${topX.toFixed(2)} ${topY.toFixed(2)}`;
  }
  const x1 = cx + r * Math.cos(startAngle);
  const y1 = cy + r * Math.sin(startAngle);
  const x2 = cx + r * Math.cos(startAngle + sweepAngle);
  const y2 = cy + r * Math.sin(startAngle + sweepAngle);
  const largeArc = sweepAngle > Math.PI ? 1 : 0;
  return `M${x1.toFixed(2)} ${y1.toFixed(2)}A${r.toFixed(2)} ${r.toFixed(2)} 0 ${largeArc} 1 ${x2.toFixed(2)} ${y2.toFixed(2)}`;
}

function buildCircularWavyPath(
  cx: number,
  cy: number,
  r: number,
  startAngle: number,
  sweepAngle: number,
  amplitude: number,
  waveCount: number,
  phaseRad: number,
): string {
  if (sweepAngle <= 0.001) return "";
  if (amplitude <= 0.05) {
    return buildCircularArcPath(cx, cy, r, startAngle, sweepAngle);
  }
  const fullSteps = Math.max(48, waveCount * 12);
  const steps = Math.max(8, Math.round((sweepAngle / (Math.PI * 2)) * fullSteps));
  let d = "";
  for (let i = 0; i <= steps; i++) {
    const theta = startAngle + (sweepAngle * i) / steps;
    const rad = r + amplitude * Math.sin(waveCount * theta - phaseRad);
    const x = cx + rad * Math.cos(theta);
    const y = cy + rad * Math.sin(theta);
    d += `${i === 0 ? "M" : "L"}${x.toFixed(2)} ${y.toFixed(2)}`;
  }
  return d;
}

function setLineAttrs(el: SVGLineElement | null, x1: number, x2: number) {
  if (!el) return;
  if (x2 > x1 + 0.5) {
    el.setAttribute("x1", x1.toFixed(2));
    el.setAttribute("x2", x2.toFixed(2));
    el.style.display = "";
  } else {
    el.style.display = "none";
  }
}

function setPathAttr(el: SVGPathElement | null, d: string) {
  if (!el) return;
  if (d) {
    el.setAttribute("d", d);
    el.style.display = "";
  } else {
    el.style.display = "none";
  }
}

export function M3ProgressBar({
  variant = "linear",
  styleMode = "wavy",
  thickness = 4,
  value,
  label,
  showPercentage = false,
  size,
  className = "",
}: M3ProgressBarProps) {
  const [reducedMotion, setReducedMotion] = useState<boolean>(() => {
    if (typeof window === "undefined" || !window.matchMedia) return false;
    return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  });

  const containerRef = useRef<HTMLDivElement | null>(null);
  const [linearWidth, setLinearWidth] = useState<number>(DEFAULT_LINEAR_WIDTH);

  // Linear SVG refs
  const active1Ref = useRef<SVGPathElement | null>(null);
  const active2Ref = useRef<SVGPathElement | null>(null);
  const track1Ref = useRef<SVGLineElement | null>(null);
  const track2Ref = useRef<SVGLineElement | null>(null);
  const track3Ref = useRef<SVGLineElement | null>(null);
  const stopDotRef = useRef<SVGCircleElement | null>(null);

  // Circular SVG refs
  const circTrackRef = useRef<SVGPathElement | null>(null);
  const circActiveRef = useRef<SVGPathElement | null>(null);

  useEffect(() => {
    if (typeof window === "undefined" || !window.matchMedia) return;
    const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
    const onChange = () => setReducedMotion(mq.matches);
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);

  useEffect(() => {
    if (variant !== "linear") return;
    const node = containerRef.current;
    if (!node || typeof ResizeObserver === "undefined") return;

    const updateWidth = (w: number) => {
      const next = Math.max(40, Math.round(w));
      setLinearWidth((prev) => (prev === next ? prev : next));
    };

    updateWidth(node.getBoundingClientRect().width || DEFAULT_LINEAR_WIDTH);
    const observer = new ResizeObserver((entries) => {
      const width = entries[0]?.contentRect?.width;
      if (width && width > 0) updateWidth(width);
    });
    observer.observe(node);
    return () => observer.disconnect();
  }, [variant]);

  const isIndeterminate = value === undefined;
  const clampedValue = value === undefined ? 0 : Math.max(0, Math.min(100, value));
  const useWavy = styleMode === "wavy" && !reducedMotion;

  // Linear exact M3 specs: 4dp flat => 4px, 4dp wavy => 10px, 8dp flat => 8px, 8dp wavy => 14px.
  const linearHeight = useWavy ? thickness + LINEAR_WAVE_AMPLITUDE * 2 : thickness;
  const linearMidY = linearHeight / 2;
  const linearPad = thickness / 2;
  const linearCenterGap = thickness + EDGE_GAP;
  const trailingSpace = thickness === 8 ? 2 : 0;
  const stopX = Math.max(linearPad, linearWidth - linearPad - trailingSpace);

  // Circular exact M3 specs: 48dp default for wavy, 40dp default for flat.
  const circularSize =
    typeof size === "number"
      ? Math.max(24, Math.min(240, Math.round(size)))
      : styleMode === "wavy"
        ? 48
        : 40;
  const circularScale = circularSize / 48;
  const circularAmp = useWavy ? CIRCULAR_WAVE_AMPLITUDE_AT_48 * circularScale : 0;
  const circularCenter = circularSize / 2;
  const circularRadius = Math.max(4, circularCenter - thickness / 2 - circularAmp);
  const circularWaveCount = Math.max(
    6,
    Math.round((Math.PI * 2 * circularRadius) / (CIRCULAR_WAVELENGTH_AT_48 * circularScale)),
  );
  const circularAngularGap = (thickness + EDGE_GAP) / circularRadius;

  // Linear animation / static paint
  useEffect(() => {
    if (variant !== "linear") return;

    const minX = linearPad;
    const maxX = Math.max(minX + 1, linearWidth - linearPad);
    const usable = maxX - minX;

    const renderFrame = (elapsedMs: number) => {
      const wavelength = isIndeterminate
        ? LINEAR_INDETERMINATE_WAVELENGTH
        : LINEAR_DETERMINATE_WAVELENGTH;
      const phaseRad = (elapsedMs / 1000) * 5.0;

      if (isIndeterminate) {
        if (stopDotRef.current) stopDotRef.current.style.display = "none";

        if (reducedMotion) {
          const s1 = minX + usable * 0.28;
          const e1 = minX + usable * 0.72;
          setPathAttr(active1Ref.current, `M${s1.toFixed(2)} ${linearMidY}L${e1.toFixed(2)} ${linearMidY}`);
          setPathAttr(active2Ref.current, "");
          setLineAttrs(track1Ref.current, minX, s1 - linearCenterGap);
          setLineAttrs(track2Ref.current, e1 + linearCenterGap, maxX);
          setLineAttrs(track3Ref.current, 0, 0);
          return;
        }

        const t = elapsedMs % LINEAR_INDET_CYCLE_MS;
        const h1 = sampleCubicBezier(0.2, 0, 0.8, 1, segmentProgress(t, 0, 750));
        const t1 = sampleCubicBezier(0.4, 0, 1, 1, segmentProgress(t, 333, 850));
        const h2 = sampleCubicBezier(0, 0, 0.65, 1, segmentProgress(t, 1000, 567));
        const t2 = sampleCubicBezier(0.1, 0, 0.45, 1, segmentProgress(t, 1267, 533));

        const segs: [number, number][] = [];
        if (h1 > t1 + 0.005) {
          segs.push([minX + usable * t1, minX + usable * h1]);
        }
        if (h2 > t2 + 0.005) {
          segs.push([minX + usable * t2, minX + usable * h2]);
        }
        segs.sort((a, b) => a[0] - b[0]);

        const amp = useWavy ? LINEAR_WAVE_AMPLITUDE : 0;
        const s0 = segs[0];
        const s1 = segs[1];

        setPathAttr(
          active1Ref.current,
          s0 ? buildWavyLinearPath(s0[0], s0[1], linearMidY, amp, wavelength, phaseRad) : "",
        );
        setPathAttr(
          active2Ref.current,
          s1 ? buildWavyLinearPath(s1[0], s1[1], linearMidY, amp, wavelength, phaseRad) : "",
        );

        if (!s0) {
          setLineAttrs(track1Ref.current, minX, maxX);
          setLineAttrs(track2Ref.current, 0, 0);
          setLineAttrs(track3Ref.current, 0, 0);
        } else if (!s1) {
          setLineAttrs(track1Ref.current, minX, s0[0] - linearCenterGap);
          setLineAttrs(track2Ref.current, s0[1] + linearCenterGap, maxX);
          setLineAttrs(track3Ref.current, 0, 0);
        } else {
          setLineAttrs(track1Ref.current, minX, s0[0] - linearCenterGap);
          setLineAttrs(track2Ref.current, s0[1] + linearCenterGap, s1[0] - linearCenterGap);
          setLineAttrs(track3Ref.current, s1[1] + linearCenterGap, maxX);
        }
        return;
      }

      // Determinate linear mode
      const frac = clampedValue / 100;
      const amp = useWavy ? computeDeterminateWaveAmp(frac, LINEAR_WAVE_AMPLITUDE) : 0;
      const activeEnd = minX + usable * frac;

      setPathAttr(active2Ref.current, "");
      setLineAttrs(track2Ref.current, 0, 0);
      setLineAttrs(track3Ref.current, 0, 0);

      if (clampedValue <= 0) {
        setPathAttr(active1Ref.current, "");
        setLineAttrs(track1Ref.current, minX, maxX);
      } else if (clampedValue >= 100) {
        setPathAttr(
          active1Ref.current,
          `M${minX.toFixed(2)} ${linearMidY.toFixed(2)}L${maxX.toFixed(2)} ${linearMidY.toFixed(2)}`,
        );
        setLineAttrs(track1Ref.current, 0, 0);
      } else {
        setPathAttr(
          active1Ref.current,
          buildWavyLinearPath(minX, Math.max(minX + 0.6, activeEnd), linearMidY, amp, wavelength, phaseRad),
        );
        setLineAttrs(track1Ref.current, activeEnd + linearCenterGap, maxX);
      }

      if (stopDotRef.current) {
        const showStop = clampedValue < 98.5;
        stopDotRef.current.style.display = showStop ? "" : "none";
        stopDotRef.current.setAttribute("cx", stopX.toFixed(2));
        stopDotRef.current.setAttribute("cy", linearMidY.toFixed(2));
      }
    };

    renderFrame(0);
    if (reducedMotion || (!useWavy && !isIndeterminate)) return;

    let rafId = 0;
    const start = performance.now();
    const tick = (now: number) => {
      renderFrame(now - start);
      rafId = requestAnimationFrame(tick);
    };
    rafId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafId);
  }, [
    clampedValue,
    isIndeterminate,
    linearCenterGap,
    linearMidY,
    linearPad,
    linearWidth,
    reducedMotion,
    stopX,
    useWavy,
    variant,
  ]);

  // Circular animation / static paint
  useEffect(() => {
    if (variant !== "circular") return;

    const renderFrame = (elapsedMs: number) => {
      const sec = elapsedMs / 1000;
      const phaseRad = sec * 4.5;

      if (isIndeterminate) {
        if (reducedMotion) {
          const start = -Math.PI / 2;
          const sweep = Math.PI * 1.1;
          setPathAttr(
            circActiveRef.current,
            buildCircularArcPath(circularCenter, circularCenter, circularRadius, start, sweep),
          );
          setPathAttr(
            circTrackRef.current,
            buildCircularArcPath(
              circularCenter,
              circularCenter,
              circularRadius,
              start + sweep + circularAngularGap,
              Math.max(0, Math.PI * 2 - sweep - circularAngularGap * 2),
            ),
          );
          return;
        }

        const baseRot = (elapsedMs / 1333) * Math.PI * 2;
        const cycle = (elapsedMs % 1500) / 1500;
        const breath = 0.5 - 0.5 * Math.cos(cycle * Math.PI * 2);
        const sweep = (0.12 + 0.62 * breath) * Math.PI * 2;
        const start = -Math.PI / 2 + baseRot;

        setPathAttr(
          circActiveRef.current,
          useWavy
            ? buildCircularWavyPath(
                circularCenter,
                circularCenter,
                circularRadius,
                start,
                sweep,
                circularAmp,
                circularWaveCount,
                phaseRad,
              )
            : buildCircularArcPath(circularCenter, circularCenter, circularRadius, start, sweep),
        );
        const trackStart = start + sweep + circularAngularGap;
        const trackSweep = Math.max(0, Math.PI * 2 - sweep - circularAngularGap * 2);
        setPathAttr(
          circTrackRef.current,
          trackSweep > 0.05
            ? buildCircularArcPath(
                circularCenter,
                circularCenter,
                circularRadius,
                trackStart,
                trackSweep,
              )
            : "",
        );
        return;
      }

      const frac = clampedValue / 100;
      const sweep = frac * Math.PI * 2;
      const start = -Math.PI / 2;
      const amp = useWavy ? computeDeterminateWaveAmp(frac, circularAmp) : 0;

      if (clampedValue <= 0) {
        setPathAttr(circActiveRef.current, "");
        setPathAttr(
          circTrackRef.current,
          buildCircularArcPath(circularCenter, circularCenter, circularRadius, start, Math.PI * 2),
        );
      } else if (clampedValue >= 100) {
        setPathAttr(
          circActiveRef.current,
          buildCircularArcPath(circularCenter, circularCenter, circularRadius, start, Math.PI * 2),
        );
        setPathAttr(circTrackRef.current, "");
      } else {
        setPathAttr(
          circActiveRef.current,
          buildCircularWavyPath(
            circularCenter,
            circularCenter,
            circularRadius,
            start,
            sweep,
            amp,
            circularWaveCount,
            phaseRad,
          ),
        );
        const trackStart = start + sweep + circularAngularGap;
        const trackSweep = Math.max(0, Math.PI * 2 - sweep - circularAngularGap * 2);
        setPathAttr(
          circTrackRef.current,
          trackSweep > 0.05
            ? buildCircularArcPath(
                circularCenter,
                circularCenter,
                circularRadius,
                trackStart,
                trackSweep,
              )
            : "",
        );
      }
    };

    renderFrame(0);
    if (reducedMotion || (!useWavy && !isIndeterminate)) return;

    let rafId = 0;
    const start = performance.now();
    const tick = (now: number) => {
      renderFrame(now - start);
      rafId = requestAnimationFrame(tick);
    };
    rafId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafId);
  }, [
    circularAmp,
    circularAngularGap,
    circularCenter,
    circularRadius,
    circularWaveCount,
    clampedValue,
    isIndeterminate,
    reducedMotion,
    useWavy,
    variant,
  ]);

  if (variant === "circular") {
    return (
      <div
        className={`m3-progress-circular${className ? ` ${className}` : ""}`}
        role="progressbar"
        aria-label={label ?? "Progress"}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={isIndeterminate ? undefined : Math.round(clampedValue)}
      >
        <div
          className="m3-progress-circular__frame"
          style={{ width: `${circularSize}px`, height: `${circularSize}px` }}
        >
          <svg
            width={circularSize}
            height={circularSize}
            viewBox={`0 0 ${circularSize} ${circularSize}`}
            className="m3-progress-circular__svg"
            aria-hidden="true"
          >
            <path
              ref={circTrackRef}
              fill="none"
              stroke="var(--m3-progress-track, var(--color-accent-tonal-bg))"
              strokeWidth={thickness}
              strokeLinecap="round"
            />
            <path
              ref={circActiveRef}
              fill="none"
              stroke="var(--color-accent-text)"
              strokeWidth={thickness}
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </svg>
          {showPercentage && !isIndeterminate && (
            <span className="m3-progress-circular__pct">{Math.round(clampedValue)}%</span>
          )}
        </div>
        {label && <span className="m3-progress__label">{label}</span>}
      </div>
    );
  }

  return (
    <div
      ref={containerRef}
      className={`m3-progress-linear${className ? ` ${className}` : ""}`}
      role="progressbar"
      aria-label={label ?? "Progress"}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={isIndeterminate ? undefined : Math.round(clampedValue)}
    >
      {(label || (showPercentage && !isIndeterminate)) && (
        <div className="m3-progress-linear__header">
          {label && <span className="m3-progress__label">{label}</span>}
          {showPercentage && !isIndeterminate && (
            <span className="m3-progress__pct">{Math.round(clampedValue)}%</span>
          )}
        </div>
      )}
      <svg
        width={linearWidth}
        height={linearHeight}
        viewBox={`0 0 ${linearWidth} ${linearHeight}`}
        className="m3-progress-linear__svg"
        style={{ height: `${linearHeight}px` }}
        aria-hidden="true"
      >
        <line
          ref={track1Ref}
          y1={linearMidY}
          y2={linearMidY}
          stroke="var(--m3-progress-track, var(--color-accent-tonal-bg))"
          strokeWidth={thickness}
          strokeLinecap="round"
        />
        <line
          ref={track2Ref}
          y1={linearMidY}
          y2={linearMidY}
          stroke="var(--m3-progress-track, var(--color-accent-tonal-bg))"
          strokeWidth={thickness}
          strokeLinecap="round"
          style={{ display: "none" }}
        />
        <line
          ref={track3Ref}
          y1={linearMidY}
          y2={linearMidY}
          stroke="var(--m3-progress-track, var(--color-accent-tonal-bg))"
          strokeWidth={thickness}
          strokeLinecap="round"
          style={{ display: "none" }}
        />
        <path
          ref={active1Ref}
          fill="none"
          stroke="var(--color-accent-text)"
          strokeWidth={thickness}
          strokeLinecap="round"
          strokeLinejoin="round"
        />
        <path
          ref={active2Ref}
          fill="none"
          stroke="var(--color-accent-text)"
          strokeWidth={thickness}
          strokeLinecap="round"
          strokeLinejoin="round"
          style={{ display: "none" }}
        />
        <circle
          ref={stopDotRef}
          cx={stopX}
          cy={linearMidY}
          r={STOP_INDICATOR_RADIUS}
          fill="var(--color-accent-text)"
          style={{ display: "none" }}
        />
      </svg>
    </div>
  );
}

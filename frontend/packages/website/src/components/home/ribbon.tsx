import { useEffect, useRef } from "react";
import clsx from "clsx";

import { REDUCED_MOTION } from "../site/motion";

/*
 * The ribbon the homepage draws behind its hero and some of its sections:
 * fine strands over a faint cloth, on a canvas, turning slowly about its own
 * length. This file is what every one of them shares: the strands, the
 * drawing and the loop. Where a ribbon runs is its `Shape`, which each of
 * them brings (HeroRibbon, ClosingRibbon).
 *
 * A ribbon ends on its canvas's edge, cut straight across, not faded out. It
 * is decoration, hidden from assistive technology, and it keeps out of the
 * page's way: it stops while it is off screen or the tab is hidden, and under
 * `prefers-reduced-motion` it is a still picture.
 */

type Rgb = readonly [number, number, number];

/**
 * Edge to edge across the ribbon: the brand teal in the middle, its
 * neighbours on the colour wheel either side.
 */
const PALETTE: ReadonlyArray<readonly [number, Rgb]> = [
  [0, [163, 230, 53]],
  [0.24, [52, 211, 153]],
  [0.5, [0, 187, 167]],
  [0.76, [34, 211, 238]],
  [1, [59, 130, 246]],
];

const STRANDS = 230;
/** Straight pieces a strand is drawn in at most. */
export const SEGMENTS = 90;
/** The cloth under the strands: wide bands of the palette, barely there. */
const CLOTH_BANDS = 14;
const CLOTH_ALPHA = 0.2;
/** How far a strand wavers from its place in the ribbon. */
const WAVER = 2.4;
/** The most pixels a canvas holds: a larger one is drawn coarser. */
const MAX_PIXELS = 8_000_000;

/*
 * One point of a ribbon's centre line: where it is, which way is across the
 * ribbon there, how far the ribbon has turned, half its width, how far a
 * strand may lie from its middle sheet, and where the strands' waver is.
 */
export const FIELDS = 9;
export const X = 0;
export const Y = 1;
export const ACROSS_X = 2;
export const ACROSS_Y = 3;
export const COS = 4;
export const SIN = 5;
export const HALF = 6;
export const DEPTH = 7;
export const WAVE = 8;

function shade(at: number): Rgb {
  const next = Math.max(
    1,
    PALETTE.findIndex(([stop]) => at <= stop),
  );
  const [from, low] = PALETTE[next - 1];
  const [to, high] = PALETTE[next];
  const mix = (at - from) / (to - from);
  const channel = (n: 0 | 1 | 2) =>
    Math.round(low[n] + (high[n] - low[n]) * mix);
  return [channel(0), channel(1), channel(2)];
}

function clothBand(index: number): Rgb {
  return shade((index + 0.5) / CLOTH_BANDS);
}

type Strand = {
  /** Where it lies across the ribbon, -1 to 1. */
  across: number;
  /** Where it lies through the ribbon's thickness, -1 to 1. */
  depth: number;
  phase: number;
  color: string;
};

function makeStrands(): Strand[] {
  // A fixed seed: the same ribbon on every visit.
  let seed = 11;
  const random = () => {
    seed = (seed * 16807) % 2147483647;
    return seed / 2147483647;
  };
  return Array.from({ length: STRANDS }, (_, index) => {
    const across = (index / (STRANDS - 1)) * 2 - 1;
    const depth = random() * 2 - 1;
    const phase = random() * Math.PI * 2;
    const alpha = 0.22 + random() * 0.33;
    // The strand's colour as it shows on the cloth beneath it. Mixed here once
    // rather than by the canvas, so that strands lying over one another where
    // the ribbon turns edge-on do not multiply into a dark knot.
    const under = clothBand(
      Math.min(CLOTH_BANDS - 1, Math.floor(((across + 1) / 2) * CLOTH_BANDS)),
    );
    const rgb = shade((across + 1) / 2).map((channel, n) =>
      Math.round(((255 - CLOTH_ALPHA * (255 - under[n])) * channel) / 255),
    );
    return {
      across,
      depth,
      phase,
      color: `rgba(${rgb.join(",")},${alpha.toFixed(2)})`,
    };
  });
}

const STRAND_LIST = makeStrands();

const CLOTH = Array.from(
  { length: CLOTH_BANDS },
  (_, index) => `rgba(${clothBand(index).join(",")},${CLOTH_ALPHA})`,
);

/** The four points of a cubic curve: `[x0, y0, x1, y1, x2, y2, x3, y3]`. */
export type Cubic = Float64Array;

/**
 * Writes where the curve is at `u`, and which way is across it there, into
 * the point of `line` that starts at `at`. `u` may pass 1: the curve carries
 * on.
 */
export function layCubicPoint(
  line: Float32Array,
  at: number,
  curve: Cubic,
  u: number,
) {
  const v = 1 - u;
  const a = v * v * v;
  const b = 3 * v * v * u;
  const c = 3 * v * u * u;
  const d = u * u * u;
  const da = 3 * v * v;
  const db = 6 * v * u;
  const dc = 3 * u * u;
  const dx =
    da * (curve[2] - curve[0]) +
    db * (curve[4] - curve[2]) +
    dc * (curve[6] - curve[4]);
  const dy =
    da * (curve[3] - curve[1]) +
    db * (curve[5] - curve[3]) +
    dc * (curve[7] - curve[5]);
  const length = Math.hypot(dx, dy) || 1;
  line[at + X] = a * curve[0] + b * curve[2] + c * curve[4] + d * curve[6];
  line[at + Y] = a * curve[1] + b * curve[3] + c * curve[5] + d * curve[7];
  line[at + ACROSS_X] = -dy / length;
  line[at + ACROSS_Y] = dx / length;
}

/**
 * One edge of a cloth band, added to the current path from `first` to `last`.
 * (A `lineTo` on an empty path starts it, so no `moveTo` is needed.)
 */
function traceEdge(
  ctx: CanvasRenderingContext2D,
  line: Float32Array,
  across: number,
  first: number,
  last: number,
) {
  const step = first < last ? 1 : -1;
  for (let j = first; j !== last + step; j += step) {
    const at = j * FIELDS;
    const offset = across * line[at + HALF] * line[at + COS];
    ctx.lineTo(
      line[at + X] + line[at + ACROSS_X] * offset,
      line[at + Y] + line[at + ACROSS_Y] * offset,
    );
  }
}

function drawCloth(
  ctx: CanvasRenderingContext2D,
  line: Float32Array,
  end: number,
) {
  ctx.globalCompositeOperation = "multiply";
  for (let band = 0; band < CLOTH_BANDS; band++) {
    ctx.beginPath();
    traceEdge(ctx, line, (band / CLOTH_BANDS) * 2 - 1, 0, end);
    traceEdge(ctx, line, ((band + 1) / CLOTH_BANDS) * 2 - 1, end, 0);
    ctx.closePath();
    ctx.fillStyle = CLOTH[band];
    ctx.fill();
  }
  ctx.globalCompositeOperation = "source-over";
}

function drawStrands(
  ctx: CanvasRenderingContext2D,
  line: Float32Array,
  end: number,
) {
  ctx.lineWidth = 1.2;
  ctx.lineCap = "round";
  for (const strand of STRAND_LIST) {
    ctx.beginPath();
    for (let j = 0; j <= end; j++) {
      const at = j * FIELDS;
      // Across the ribbon as it faces us, through its thickness as it turns
      // edge-on, and a slight waver of its own.
      const offset =
        strand.across * line[at + HALF] * line[at + COS] -
        strand.depth * line[at + DEPTH] * line[at + SIN] +
        WAVER * Math.sin(line[at + WAVE] + strand.phase);
      ctx.lineTo(
        line[at + X] + line[at + ACROSS_X] * offset,
        line[at + Y] + line[at + ACROSS_Y] * offset,
      );
    }
    ctx.strokeStyle = strand.color;
    ctx.stroke();
  }
}

/** Where one ribbon runs. */
export type Shape = {
  /**
   * Seconds into its motion the ribbon starts at: a moment it is already
   * twisted, not one it lies flat at. It is also the still picture reduced
   * motion gets.
   */
  start: number;
  /**
   * What the ribbon is laid out against, besides the box its canvas lies in:
   * `measure` is called again when one of them changes size.
   */
  watch: Element[];
  /**
   * Reads the page's layout, and may size the canvas's box. Answers the size
   * the canvas is drawn at, in CSS pixels, or nothing when there is no room
   * for the ribbon.
   */
  measure(): { width: number; height: number } | undefined;
  /**
   * Writes the centre line at `time` into `line`, at most `SEGMENTS + 1`
   * points, and answers the last point written.
   */
  lay(line: Float32Array, time: number): number;
};

/** Runs a ribbon on `ctx`'s canvas until the returned function is called. */
function runRibbon(ctx: CanvasRenderingContext2D, shape: Shape) {
  const canvas = ctx.canvas;
  const line = new Float32Array((SEGMENTS + 1) * FIELDS);
  const reducedMotion = window.matchMedia(REDUCED_MOTION);
  let time = shape.start;
  /** Canvas pixels to a CSS pixel, or 0 while there is no room. */
  let scale = 0;
  let onScreen = true;
  let request = 0;
  let last = 0;

  const draw = () => {
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    if (!scale) return;
    ctx.setTransform(scale, 0, 0, scale, 0, 0);
    const end = shape.lay(line, time);
    drawCloth(ctx, line, end);
    drawStrands(ctx, line, end);
  };

  const fit = () => {
    const size = shape.measure();
    if (!size) {
      scale = 0;
      return;
    }
    scale = Math.min(
      2,
      window.devicePixelRatio || 1,
      Math.sqrt(MAX_PIXELS / (size.width * size.height)),
    );
    canvas.width = Math.round(size.width * scale);
    canvas.height = Math.round(size.height * scale);
  };

  const tick = (now: number) => {
    // `last` is 0 on the first frame after a stop, so the ribbon resumes
    // where it left off.
    if (last) time += Math.min(0.05, (now - last) / 1000);
    last = now;
    draw();
    request = requestAnimationFrame(tick);
  };

  const update = () => {
    const moving =
      onScreen && !document.hidden && !reducedMotion.matches && scale !== 0;
    if (moving === (request !== 0)) return;
    cancelAnimationFrame(request);
    last = 0;
    request = moving ? requestAnimationFrame(tick) : 0;
  };

  const resized = new ResizeObserver(() => {
    fit();
    // Sizing a canvas clears it.
    draw();
    update();
  });
  // The box the canvas lies in, not the canvas: a shape may size that.
  if (canvas.parentElement) resized.observe(canvas.parentElement);
  for (const element of shape.watch) resized.observe(element);
  const seen = new IntersectionObserver((entries) => {
    for (const entry of entries) onScreen = entry.isIntersecting;
    update();
  });
  seen.observe(canvas);
  reducedMotion.addEventListener("change", update);
  document.addEventListener("visibilitychange", update);

  return () => {
    cancelAnimationFrame(request);
    resized.disconnect();
    seen.disconnect();
    reducedMotion.removeEventListener("change", update);
    document.removeEventListener("visibilitychange", update);
  };
}

/**
 * The canvas a ribbon is drawn on, for a `relative isolate` box: it lies
 * behind what else the box holds. `shape` is asked once, when the canvas is
 * on the page, and may answer nothing if what the ribbon is laid out against
 * is missing. It must be the same function on every render.
 */
export function RibbonCanvas({
  shape,
  className,
}: Readonly<{
  shape: (canvas: HTMLCanvasElement) => Shape | undefined;
  className?: string;
}>) {
  const canvas = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const ctx = canvas.current?.getContext("2d");
    const made = ctx ? shape(ctx.canvas) : undefined;
    return ctx && made ? runRibbon(ctx, made) : undefined;
  }, [shape]);

  return (
    <canvas
      ref={canvas}
      aria-hidden="true"
      className={clsx("pointer-events-none absolute -z-10", className)}
    />
  );
}

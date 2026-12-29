import { type RefObject, useEffect, useRef } from "react";

import { REDUCED_MOTION } from "../site/motion";

/*
 * The ribbon behind the homepage hero: fine strands over a faint cloth, drawn
 * on a canvas, turning slowly about its own length. It runs on behind what
 * follows the hero, as far as the bottom of an element it is given, and ends
 * there on the canvas's edge: cut straight across, not faded out. It is
 * decoration, hidden from assistive technology, and it keeps out of the
 * page's way: it is drawn only where there is room beside the hero's copy (so
 * not on a narrow screen), it stops while it is off screen or the tab is
 * hidden, and under `prefers-reduced-motion` it is a still picture.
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
/** Straight pieces a strand is drawn in at most: fewer on a short canvas. */
const SEGMENTS = 90;
/**
 * How far along the centre line each piece goes. The line's curve is drawn
 * for 0 to 1 and the pieces carry on past that, down the same curve, so that
 * a tall canvas cuts the ribbon off before the strands run out.
 */
const STEP = 1.25 / SEGMENTS;
/** The cloth under the strands: wide bands of the palette, barely there. */
const CLOTH_BANDS = 14;
const CLOTH_ALPHA = 0.2;
/** How far a strand may lie from the ribbon's middle, at its start and end. */
const THIN = 8;
const THICKNESS = 20;

/**
 * The room beside the copy the ribbon was drawn for. In more or less it
 * scales, and in less than `MIN_ROOM` it is left out.
 */
const ROOM = 680;
const MIN_ROOM = 380;
const GAP = 16;
/**
 * Seconds into its motion the ribbon starts at: a moment it is already
 * twisted beside the copy, not one it lies flat at. It is also the still
 * picture reduced motion gets.
 */
const START = 84;
/** The most pixels the canvas holds: a wider screen gets a coarser one. */
const MAX_PIXELS = 8_000_000;

// One point of the ribbon's centre line: where it is, which way is across the
// ribbon there, how far the ribbon has turned, and half its width.
const FIELDS = 7;
const X = 0;
const Y = 1;
const ACROSS_X = 2;
const ACROSS_Y = 3;
const COS = 4;
const SIN = 5;
const HALF = 6;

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

const CLOTH = Array.from(
  { length: CLOTH_BANDS },
  (_, index) => `rgba(${clothBand(index).join(",")},${CLOTH_ALPHA})`,
);

type Frame = {
  /** Seconds the ribbon has been moving. */
  time: number;
  /** Where the room beside the copy starts, and how wide it is. */
  left: number;
  room: number;
  /** The canvas's height: the ribbon is drawn no further down. */
  height: number;
};

/**
 * The centre line, a cubic curve from under the navbar down and out past the
 * right edge, written into `line` a point at a time. It stops at the first
 * point whose whole width is under the canvas. Answers the last point
 * written.
 */
function layCentreLine(
  line: Float32Array,
  { time, left, room, height }: Frame,
): number {
  const scale = room / ROOM;
  const sway = (reach: number, speed: number, phase: number) =>
    reach * Math.sin(time * speed + phase);
  const x0 = left + 0.153 * room + sway(24 * scale, 0.13, 0);
  const x1 = left + 0.068 * room + sway(44 * scale, 0.1, 1);
  const x2 = left + 0.851 * room + sway(40 * scale, 0.08, 2);
  const x3 = left + 1.043 * room;
  const y0 = -102;
  const y1 = 294;
  const y2 = 210 + sway(26, 0.11, 3);
  const y3 = 1028;

  for (let j = 0; j <= SEGMENTS; j++) {
    const u = j * STEP;
    const v = 1 - u;
    const dx =
      3 * v * v * (x1 - x0) + 6 * v * u * (x2 - x1) + 3 * u * u * (x3 - x2);
    const dy =
      3 * v * v * (y1 - y0) + 6 * v * u * (y2 - y1) + 3 * u * u * (y3 - y2);
    const length = Math.hypot(dx, dy) || 1;
    const turn = 2.5 * u + 0.8 * Math.sin(u * 2.6 - time * 0.16) + time * 0.05;
    const at = j * FIELDS;
    line[at + X] =
      v * v * v * x0 + 3 * v * v * u * x1 + 3 * v * u * u * x2 + u * u * u * x3;
    line[at + Y] =
      v * v * v * y0 + 3 * v * v * u * y1 + 3 * v * u * u * y2 + u * u * u * y3;
    line[at + ACROSS_X] = -dy / length;
    line[at + ACROSS_Y] = dx / length;
    line[at + COS] = Math.cos(turn);
    line[at + SIN] = Math.sin(turn);
    line[at + HALF] = Math.min(0.402 * room, (50 + 230 * u ** 0.85) * scale);
    if (line[at + Y] - line[at + HALF] - THICKNESS > height) return j;
  }
  return SEGMENTS;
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
  strands: Strand[],
  time: number,
) {
  ctx.lineWidth = 1.2;
  ctx.lineCap = "round";
  for (const strand of strands) {
    ctx.beginPath();
    for (let j = 0; j <= end; j++) {
      const u = j * STEP;
      const at = j * FIELDS;
      // Across the ribbon as it faces us, through its thickness as it turns
      // edge-on, and a slight waver of its own.
      const offset =
        strand.across * line[at + HALF] * line[at + COS] -
        strand.depth * (THIN + (THICKNESS - THIN) * u) * line[at + SIN] +
        2.4 * Math.sin(u * 11 + strand.phase + time * 0.45);
      ctx.lineTo(
        line[at + X] + line[at + ACROSS_X] * offset,
        line[at + Y] + line[at + ACROSS_Y] * offset,
      );
    }
    ctx.strokeStyle = strand.color;
    ctx.stroke();
  }
}

/**
 * How far down `box` the bottom of `element` is. By layout, not by where it
 * is drawn: the page's load-in moves things as it plays.
 */
function bottomWithin(element: HTMLElement, box: Element | null): number {
  let bottom = element.offsetHeight;
  let at: Element | null = element;
  while (at instanceof HTMLElement && at !== box) {
    bottom += at.offsetTop;
    at = at.offsetParent;
  }
  return bottom;
}

type Beside = {
  /** The ribbon is drawn to the right of this. */
  copy: HTMLElement;
  /** The ribbon is cut off at the bottom of this. */
  until: HTMLElement;
};

/**
 * The canvas, made as tall as the ribbon is long and sized for the screen,
 * and where the room beside the copy is. Answers the canvas's scale.
 */
function fit(canvas: HTMLCanvasElement, { copy, until }: Beside, frame: Frame) {
  const width = canvas.clientWidth;
  // Not displayed, on a narrow screen: there is nothing to size.
  if (!width) {
    frame.room = 0;
    return 1;
  }
  frame.height = bottomWithin(until, canvas.offsetParent);
  const scale = Math.min(
    2,
    window.devicePixelRatio || 1,
    Math.sqrt(MAX_PIXELS / (width * frame.height)),
  );
  canvas.style.height = `${frame.height}px`;
  canvas.width = Math.round(width * scale);
  canvas.height = Math.round(frame.height * scale);
  frame.left =
    copy.getBoundingClientRect().right -
    canvas.getBoundingClientRect().left +
    GAP;
  frame.room = width - frame.left;
  return scale;
}

/**
 * Runs the ribbon on `ctx`'s canvas, beside what it is given, until the
 * returned function is called.
 */
function runRibbon(ctx: CanvasRenderingContext2D, beside: Beside) {
  const canvas = ctx.canvas;
  const strands = makeStrands();
  const line = new Float32Array((SEGMENTS + 1) * FIELDS);
  const reducedMotion = window.matchMedia(REDUCED_MOTION);
  const frame: Frame = { time: START, left: 0, room: 0, height: 0 };
  let scale = 1;
  let onScreen = true;
  let request = 0;
  let last = 0;

  const draw = () => {
    ctx.setTransform(scale, 0, 0, scale, 0, 0);
    ctx.clearRect(0, 0, canvas.clientWidth, frame.height);
    if (frame.room < MIN_ROOM) return;
    const end = layCentreLine(line, frame);
    drawCloth(ctx, line, end);
    drawStrands(ctx, line, end, strands, frame.time);
  };

  const tick = (now: number) => {
    // `last` is 0 on the first frame after a stop, so the ribbon resumes
    // where it left off.
    if (last) frame.time += Math.min(0.05, (now - last) / 1000);
    last = now;
    draw();
    request = requestAnimationFrame(tick);
  };

  const update = () => {
    const moving =
      onScreen &&
      !document.hidden &&
      !reducedMotion.matches &&
      frame.room >= MIN_ROOM;
    if (moving === (request !== 0)) return;
    cancelAnimationFrame(request);
    last = 0;
    request = moving ? requestAnimationFrame(tick) : 0;
  };

  const resized = new ResizeObserver(() => {
    scale = fit(canvas, beside, frame);
    // Sizing a canvas clears it.
    draw();
    update();
  });
  // The box the canvas lies in, not the canvas, whose size is set here.
  const watched = [canvas.parentElement, beside.copy, beside.until];
  for (const element of watched) if (element) resized.observe(element);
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
 * The hero's ribbon, for the top of a `relative isolate` box that holds the
 * hero and what follows it: it is drawn behind them. `beside` is the hero's
 * copy, which the ribbon is drawn to the right of, and the ribbon is cut off
 * at the bottom of `until`.
 */
export default function HeroRibbon({
  beside,
  until,
}: Readonly<{
  beside: RefObject<HTMLElement | null>;
  until: RefObject<HTMLElement | null>;
}>) {
  const canvas = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const ctx = canvas.current?.getContext("2d");
    if (!ctx || !beside.current || !until.current) return undefined;
    return runRibbon(ctx, { copy: beside.current, until: until.current });
  }, [beside, until]);

  return (
    <canvas
      ref={canvas}
      aria-hidden="true"
      className="pointer-events-none absolute inset-x-0 top-0 -z-10 hidden w-full lg:block"
    />
  );
}

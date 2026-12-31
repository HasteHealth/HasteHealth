import { type RefObject, useCallback } from "react";

import {
  COS,
  type Cubic,
  DEPTH,
  FIELDS,
  HALF,
  RibbonCanvas,
  SEGMENTS,
  type Shape,
  SIN,
  WAVE,
  Y,
  layCubicPoint,
} from "./ribbon";

/*
 * The ribbon behind the homepage hero (see ribbon.tsx). It runs behind the
 * hero and what follows it as far as the bottom of an element it is given,
 * `until`, on one of two courses:
 *
 * - beside the hero's copy, where there is room there: down from under the
 *   navbar and out to the right, cut off at the bottom of `until`;
 * - along the page's edge, where there is not: in over the right edge beside
 *   the headline, down that edge behind the copy and in the page's margin
 *   beside `until`'s row, and round under the bottom of that row, where what
 *   follows the row covers it.
 *
 * Along the edge it has fewer strands, so that the copy still reads.
 */
type Course = "beside" | "edge";

/**
 * The room beside the copy the ribbon was drawn for. In more or less it
 * scales, and in less than `MIN_ROOM` it keeps to the page's edge.
 */
const ROOM = 680;
const MIN_ROOM = 430;
const GAP = 16;
/**
 * The most strands to a pixel of its width along the edge: more of them hide
 * the copy.
 */
const DENSITY = 0.4;
/**
 * Along the edge the ribbon is measured in units: the page's width on a
 * phone, and on a wider page no more than this share of the ribbon's height,
 * so that it stays a band at the edge.
 */
const EDGE_UNIT = 0.5;
/**
 * Half the ribbon's width where it comes in and where it ends, the radius of
 * its turn under `until`'s row, and how far past the page's right edge and to
 * the left of it the first two points of its curve lie, in units.
 */
const EDGE_HALF_START = 0.22;
const EDGE_HALF_END = 0.3;
const EDGE_TURN = 0.45;
const EDGE_OUT = 0.3;
const EDGE_IN = 0.4;
/** How far down its height the curve's second point lies below its first. */
const EDGE_DROP = 0.12;
/**
 * On a page wider than a unit the ribbon comes in flatter, and the top of the
 * canvas would cut it off in a straight line. It starts lower there, for its
 * upper edge to meet the page's right edge this far below the canvas's top:
 * in full once the page is `EDGE_EASE` of a unit wider than one, and by a
 * share of that before.
 */
const EDGE_CLEAR = 24;
const EDGE_EASE = 0.1;
/** The part of its length there that comes before the turn. */
const EDGE_DOWN = 0.8;
/** How far a strand lies past the ribbon's width at most, through its depth. */
const EDGE_SPARE = 6;
/** A quarter circle as a cubic curve: where its two inner points lie. */
const QUARTER = 0.5523;
/** How far a strand may lie from the ribbon's middle, at its start and end. */
const THIN = 8;
const THICKNESS = 20;
/**
 * How far along the centre line each piece of a strand goes. The line's curve
 * is drawn for 0 to 1 and the pieces carry on past that, down the same curve,
 * so that a tall canvas cuts the ribbon off before the strands run out.
 */
const STEP = 1.25 / SEGMENTS;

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

/**
 * The ribbon to the right of `copy`, cut off at the bottom of `until`, on a
 * canvas this makes that tall.
 */
function heroShape(
  canvas: HTMLCanvasElement,
  copy: HTMLElement,
  until: HTMLElement,
): Shape {
  const curve: Cubic = new Float64Array(8);
  /** Along the edge, the turn under `until`: the curve goes on into it. */
  const round: Cubic = new Float64Array(8);
  let course: Course = "beside";
  let width = 0;
  let height = 0;
  /** Where the ribbon's room beside the copy starts, and how wide it is. */
  let left = 0;
  let room = 0;
  /**
   * Along the edge: the middle of the page's margin to the right of `until`'s
   * row, what the ribbon is measured in, and how far down the canvas it comes
   * in.
   */
  let margin = 0;
  let unit = 0;
  let top = 0;

  return {
    start: 84,
    watch: [copy, until],

    measure() {
      width = canvas.clientWidth;
      // Not laid out: there is nothing to size.
      if (!width) return undefined;
      const origin = canvas.getBoundingClientRect().left;
      height = bottomWithin(until, canvas.offsetParent);
      left = copy.getBoundingClientRect().right - origin + GAP;
      room = width - left;
      if (room >= MIN_ROOM) {
        course = "beside";
        canvas.style.height = `${height}px`;
        return { width, height };
      }
      course = "edge";
      const row = until.parentElement ?? until;
      margin = (row.getBoundingClientRect().right - origin + width) / 2;
      // As far as what follows `until`'s row, which the ribbon goes under.
      let next = until.nextElementSibling;
      while (next instanceof HTMLElement && next.offsetTop <= until.offsetTop)
        next = next.nextElementSibling;
      if (next instanceof HTMLElement)
        height += next.offsetTop - until.offsetTop - until.offsetHeight;
      canvas.style.height = `${height}px`;
      unit = Math.min(width, EDGE_UNIT * height);
      // Started at the canvas's top, the ribbon's upper edge meets the
      // page's right edge this far above the top: it starts half a width up
      // its slope from the centre line, and comes down along the slope.
      const half = EDGE_HALF_START * unit;
      const run = (EDGE_OUT + EDGE_IN) * unit;
      const drop = EDGE_DROP * height;
      const slope = Math.hypot(run, drop);
      const above =
        (half * run) / slope -
        ((EDGE_OUT * unit - (half * drop) / slope) * drop) / run;
      top =
        Math.max(0, above + EDGE_CLEAR) *
        Math.min(1, (width / unit - 1) / EDGE_EASE);
      return { width, height, strands: DENSITY * 2 * EDGE_HALF_END * unit };
    },

    // A cubic curve from under the navbar down and out past the right edge.
    // It stops at the first point whose whole width is under the canvas.
    // Along the edge it is two curves: in from the right and down the margin,
    // then a quarter turn to the left that starts where the innermost strand
    // comes to the canvas's bottom as the turn ends, so that the canvas cuts
    // off every strand.
    lay(line, time) {
      const scale = room / ROOM;
      const sway = (reach: number, speed: number, phase: number) =>
        reach * Math.sin(time * speed + phase);
      if (course === "edge") {
        const turn = EDGE_TURN * unit;
        const from = height + EDGE_SPARE - turn + EDGE_HALF_END * unit;
        curve[0] = width + EDGE_OUT * unit + sway(0.03 * unit, 0.13, 0);
        curve[1] = top;
        curve[2] = width - EDGE_IN * unit + sway(0.04 * unit, 0.1, 1);
        curve[3] = top + EDGE_DROP * height + sway(0.02 * height, 0.11, 3);
        curve[4] = margin;
        curve[5] = from - 0.35 * height;
        curve[6] = margin;
        curve[7] = from;
        round[0] = margin;
        round[1] = from;
        round[2] = margin;
        round[3] = from + QUARTER * turn;
        round[4] = margin - turn + QUARTER * turn;
        round[5] = from + turn;
        round[6] = margin - turn;
        round[7] = from + turn;
      } else {
        curve[0] = left + 0.153 * room + sway(24 * scale, 0.13, 0);
        curve[1] = -102;
        curve[2] = left + 0.068 * room + sway(44 * scale, 0.1, 1);
        curve[3] = 294;
        curve[4] = left + 0.851 * room + sway(40 * scale, 0.08, 2);
        curve[5] = 210 + sway(26, 0.11, 3);
        curve[6] = left + 1.043 * room;
        curve[7] = 1028;
      }

      for (let j = 0; j <= SEGMENTS; j++) {
        const u = course === "edge" ? j / SEGMENTS : j * STEP;
        const at = j * FIELDS;
        const turn =
          2.5 * u + 0.8 * Math.sin(u * 2.6 - time * 0.16) + time * 0.05;
        if (course !== "edge") layCubicPoint(line, at, curve, u);
        else if (u < EDGE_DOWN) layCubicPoint(line, at, curve, u / EDGE_DOWN);
        else layCubicPoint(line, at, round, (u - EDGE_DOWN) / (1 - EDGE_DOWN));
        line[at + COS] = Math.cos(turn);
        line[at + SIN] = Math.sin(turn);
        line[at + HALF] =
          course === "edge"
            ? (EDGE_HALF_START +
                (EDGE_HALF_END - EDGE_HALF_START) * u ** 0.85) *
              unit
            : Math.min(0.402 * room, (50 + 230 * u ** 0.85) * scale);
        line[at + DEPTH] = THIN + (THICKNESS - THIN) * u;
        line[at + WAVE] = u * 11 + time * 0.45;
        if (line[at + Y] - line[at + HALF] - THICKNESS > height) return j;
      }
      return SEGMENTS;
    },
  };
}

/**
 * The hero's ribbon, for the top of a `relative isolate` box that holds the
 * hero and what follows it: it is drawn behind them. `beside` is the hero's
 * copy, which the ribbon is drawn to the right of where there is room, and
 * the ribbon is cut off at the bottom of `until`.
 */
export default function HeroRibbon({
  beside,
  until,
}: Readonly<{
  beside: RefObject<HTMLElement | null>;
  until: RefObject<HTMLElement | null>;
}>) {
  const shape = useCallback(
    (canvas: HTMLCanvasElement) =>
      beside.current && until.current
        ? heroShape(canvas, beside.current, until.current)
        : undefined,
    [beside, until],
  );

  return <RibbonCanvas shape={shape} className="inset-x-0 top-0 w-full" />;
}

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
 * `until`, on one of three courses:
 *
 * - beside the hero's copy, where there is room there: down from under the
 *   navbar and out to the right, cut off at the bottom of `until`;
 * - behind the copy, where there is no room beside it: down the right two
 *   fifths of the page and on down the page's edge beside `until`, cut off
 *   at its bottom;
 * - along the page's edge, on a phone: in over the right edge beside the
 *   headline, down that edge behind the copy and in the page's margin beside
 *   `until`, and round under the bottom of `until`, where what follows
 *   `until` covers it.
 *
 * Behind the copy it has fewer strands, so that the copy still reads.
 */
type Course = "beside" | "behind" | "edge";

/**
 * The room beside the copy the ribbon was drawn for. In more or less it
 * scales, and in less than `MIN_ROOM` it runs behind the copy.
 */
const ROOM = 680;
const MIN_ROOM = 380;
const GAP = 16;
/** The share of the page's width the ribbon has where it runs behind the copy. */
const SHARE = 0.4;
/** The most strands to a pixel of its width there: more of them hide the copy. */
const DENSITY = 0.4;
/**
 * Tailwind's `sm`, from which the grid under the hero has more than one
 * column. Under it is a phone, and the ribbon keeps to the page's edge.
 */
const COLUMNS = "(width >= 40rem)";
/**
 * Along the edge: half the ribbon's width where it comes in and where it
 * ends, and the radius of its turn under `until`, as shares of the page's
 * width.
 */
const EDGE_HALF_START = 0.22;
const EDGE_HALF_END = 0.3;
const EDGE_TURN = 0.45;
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
  /** Where the ribbon's room starts, beside the copy or behind it, and how wide it is. */
  let left = 0;
  let room = 0;
  /** How far down the canvas `until` starts. */
  let fold = 0;
  /** The middle of the page's margin to the right of `until`. */
  let margin = 0;

  return {
    start: 84,
    watch: [copy, until],

    measure() {
      width = canvas.clientWidth;
      // Not laid out: there is nothing to size.
      if (!width) return undefined;
      const origin = canvas.getBoundingClientRect().left;
      height = bottomWithin(until, canvas.offsetParent);
      fold = height - until.offsetHeight;
      left = copy.getBoundingClientRect().right - origin + GAP;
      room = width - left;
      if (room >= MIN_ROOM) {
        course = "beside";
      } else if (window.matchMedia(COLUMNS).matches) {
        course = "behind";
        room = SHARE * width;
        left = width - room;
      } else {
        course = "edge";
        margin = (until.getBoundingClientRect().right - origin + width) / 2;
        // As far as what follows `until`, which the ribbon goes under.
        const next = until.nextElementSibling;
        if (next instanceof HTMLElement)
          height += next.offsetTop - until.offsetTop - until.offsetHeight;
      }
      canvas.style.height = `${height}px`;
      if (course === "beside") return { width, height };
      const span = course === "behind" ? room : 2 * EDGE_HALF_END * width;
      return { width, height, strands: DENSITY * span };
    },

    // A cubic curve from under the navbar down and out past the right edge
    // or, behind the copy, down to the page's edge beside `until`. It stops
    // at the first point whose whole width is under the canvas. Along the
    // edge it is two curves: in from the right and down the margin, then a
    // quarter turn to the left that starts where the innermost strand comes
    // to the canvas's bottom as the turn ends, so that the canvas cuts off
    // every strand.
    lay(line, time) {
      const scale = room / ROOM;
      const sway = (reach: number, speed: number, phase: number) =>
        reach * Math.sin(time * speed + phase);
      if (course === "edge") {
        const turn = EDGE_TURN * width;
        const from = height + EDGE_SPARE - turn + EDGE_HALF_END * width;
        curve[0] = 1.3 * width + sway(0.03 * width, 0.13, 0);
        curve[1] = 0;
        curve[2] = 0.6 * width + sway(0.04 * width, 0.1, 1);
        curve[3] = 0.12 * height + sway(0.02 * height, 0.11, 3);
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
      } else if (course === "behind") {
        curve[0] = left + 0.62 * room + sway(0.04 * room, 0.13, 0);
        curve[1] = -0.1 * fold;
        curve[2] = left + 0.1 * room + sway(0.08 * room, 0.1, 1);
        curve[3] = 0.45 * fold;
        curve[4] = left + 0.9 * room + sway(0.08 * room, 0.08, 2);
        curve[5] = 0.7 * fold + sway(0.03 * fold, 0.11, 3);
        curve[6] = left + 0.94 * room;
        curve[7] = height;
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
        else
          layCubicPoint(line, at, round, (u - EDGE_DOWN) / (1 - EDGE_DOWN));
        line[at + COS] = Math.cos(turn);
        line[at + SIN] = Math.sin(turn);
        line[at + HALF] =
          course === "edge"
            ? (EDGE_HALF_START +
                (EDGE_HALF_END - EDGE_HALF_START) * u ** 0.85) *
              width
            : course === "behind"
              ? (0.3 + 0.2 * Math.min(1, u) ** 0.85) * room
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

  return (
    <RibbonCanvas shape={shape} className="inset-x-0 top-0 w-full" />
  );
}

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
 * The ribbon behind the homepage hero (see ribbon.tsx). It comes down from
 * under the navbar beside the hero's copy and out to the right, and runs on
 * behind what follows the hero as far as the bottom of an element it is
 * given, where it is cut off. It is drawn only where there is room beside the
 * copy, so not on a narrow screen.
 */

/**
 * The room beside the copy the ribbon was drawn for. In more or less it
 * scales, and in less than `MIN_ROOM` it is left out.
 */
const ROOM = 680;
const MIN_ROOM = 380;
const GAP = 16;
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
  /** Where the room beside the copy starts, and how wide it is. */
  let left = 0;
  let room = 0;
  let height = 0;

  return {
    start: 84,
    watch: [copy, until],

    measure() {
      const width = canvas.clientWidth;
      // Not displayed, on a narrow screen: there is nothing to size.
      if (!width) return undefined;
      height = bottomWithin(until, canvas.offsetParent);
      canvas.style.height = `${height}px`;
      left =
        copy.getBoundingClientRect().right -
        canvas.getBoundingClientRect().left +
        GAP;
      room = width - left;
      return room < MIN_ROOM ? undefined : { width, height };
    },

    // A cubic curve from under the navbar down and out past the right edge.
    // It stops at the first point whose whole width is under the canvas.
    lay(line, time) {
      const scale = room / ROOM;
      const sway = (reach: number, speed: number, phase: number) =>
        reach * Math.sin(time * speed + phase);
      curve[0] = left + 0.153 * room + sway(24 * scale, 0.13, 0);
      curve[1] = -102;
      curve[2] = left + 0.068 * room + sway(44 * scale, 0.1, 1);
      curve[3] = 294;
      curve[4] = left + 0.851 * room + sway(40 * scale, 0.08, 2);
      curve[5] = 210 + sway(26, 0.11, 3);
      curve[6] = left + 1.043 * room;
      curve[7] = 1028;

      for (let j = 0; j <= SEGMENTS; j++) {
        const u = j * STEP;
        const at = j * FIELDS;
        const turn =
          2.5 * u + 0.8 * Math.sin(u * 2.6 - time * 0.16) + time * 0.05;
        layCubicPoint(line, at, curve, u);
        line[at + COS] = Math.cos(turn);
        line[at + SIN] = Math.sin(turn);
        line[at + HALF] = Math.min(
          0.402 * room,
          (50 + 230 * u ** 0.85) * scale,
        );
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
  const shape = useCallback(
    (canvas: HTMLCanvasElement) =>
      beside.current && until.current
        ? heroShape(canvas, beside.current, until.current)
        : undefined,
    [beside, until],
  );

  return (
    <RibbonCanvas
      shape={shape}
      className="inset-x-0 top-0 hidden w-full lg:block"
    />
  );
}

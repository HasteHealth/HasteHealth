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
  layCubicPoint,
} from "./ribbon";

/*
 * The ribbon in the box that closes the homepage (see ribbon.tsx). It comes
 * in at the box's left edge, dips under the copy in the middle, where only
 * its top shows above the box's bottom edge, and climbs out at the right
 * edge. The box cuts it off.
 */

/** The box's width the ribbon was drawn for. In more or less it scales. */
const WIDTH = 1150;
/** Under this width the copy fills the box, and the ribbon keeps beneath it. */
const NARROW = 760;

function closingShape(canvas: HTMLCanvasElement): Shape {
  const curve: Cubic = new Float64Array(8);
  let width = 0;
  let height = 0;

  return {
    start: 168,
    watch: [],

    measure() {
      width = canvas.clientWidth;
      height = canvas.clientHeight;
      return width && height ? { width, height } : undefined;
    },

    lay(line, time) {
      const narrow = width < NARROW;
      const scale = Math.min(1.2, Math.max(0.6, width / WIDTH));
      const sway = (reach: number, speed: number, phase: number) =>
        reach * Math.sin(time * speed + phase);
      curve[0] = -60;
      curve[1] = height * (narrow ? 0.93 : 0.8) + sway(8, 0.13, 0);
      curve[2] = width * 0.3;
      curve[3] = height * (narrow ? 1.07 : 1.22) + sway(8, 0.1, 1);
      curve[4] = width * (narrow ? 0.7 : 0.86);
      curve[5] = height * (narrow ? 1.07 : 1.3) + sway(8, 0.08, 2);
      curve[6] = width + (narrow ? 40 : 80) + sway(14, 0.11, 3);
      curve[7] = height * (narrow ? 0.86 : -0.2);

      for (let j = 0; j <= SEGMENTS; j++) {
        const u = j / SEGMENTS;
        const at = j * FIELDS;
        const turn =
          0.9 + 2.3 * u + 0.7 * Math.sin(u * 2.6 - time * 0.16) + time * 0.05;
        layCubicPoint(line, at, curve, u);
        line[at + COS] = Math.cos(turn);
        line[at + SIN] = Math.sin(turn);
        line[at + HALF] = (narrow ? 30 + 22 * u : 36 + 56 * u) * scale;
        line[at + DEPTH] = 8 + 10 * u;
        line[at + WAVE] = u * 11 + time * 0.45;
      }
      return SEGMENTS;
    },
  };
}

/** The closing box's ribbon, for a `relative isolate` box that clips it. */
export default function ClosingRibbon() {
  return (
    <RibbonCanvas shape={closingShape} className="inset-0 h-full w-full" />
  );
}

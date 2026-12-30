/*
 * The colours of the homepage's ribbon (home/ribbon.tsx), and of what is
 * coloured to go with it.
 */

export type Rgb = readonly [number, number, number];

/**
 * Edge to edge across the ribbon: the brand teal in the middle, its
 * neighbours on the colour wheel either side.
 */
export const PALETTE: ReadonlyArray<readonly [number, Rgb]> = [
  [0, [163, 230, 53]],
  [0.24, [52, 211, 153]],
  [0.5, [0, 187, 167]],
  [0.76, [34, 211, 238]],
  [1, [59, 130, 246]],
];

/** The palette's colour at `at`, 0 to 1. */
export function shade(at: number): Rgb {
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

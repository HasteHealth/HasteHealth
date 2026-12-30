import type { CSSProperties } from "react";
import clsx from "clsx";

import { PALETTE } from "../site/palette";
import styles from "./styles.module.css";

/** The ribbon's colours for the styles: `--ribbon-0` to `--ribbon-4`. */
const COLOURS = Object.fromEntries(
  PALETTE.map(([, rgb], n) => [`--ribbon-${n}`, `rgb(${rgb.join(" ")})`]),
) as CSSProperties;

/**
 * A quiet pattern where a section of the homepage has room to spare, with
 * the ribbon's colours passing slowly through it: `dots` either side of a
 * section's copy, under lights that wander; `ticks` along a line, which a
 * swell runs down; `rings` in a corner, which a pulse spreads across. It is
 * all in the styles (styles.module.css, "Backdrops"), so it needs no script.
 *
 * For a `relative isolate` box; `className` places it there.
 */
export default function Backdrop({
  pattern,
  className,
}: Readonly<{ pattern: "dots" | "ticks" | "rings"; className?: string }>) {
  return (
    <div
      className={clsx(styles.backdrop, styles[pattern], className)}
      style={COLOURS}
      aria-hidden="true"
    />
  );
}

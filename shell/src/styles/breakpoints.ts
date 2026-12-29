// The size classes' breakpoints, defined once (wiki: UI component guidelines, "3. Width").
//
// A CSS custom property cannot sit in an `@media` or `@container` condition, so the stylesheets
// write `bp(regular)` / `bp(wide)` there and `breakpointsPlugin` in vite.config.ts replaces them
// with these values before any other CSS step; `sizeClassOf` feeds a plugin view's `size` from the
// same numbers. Pure module (no DOM): vite.config.ts and the tests import it in Node.
//
//   compact  width < 48rem   (768 px: the phone layout, one column)
//   regular  48rem <= width < 75rem
//   wide     width >= 75rem  (1200 px)
//   short    height < 32rem  (512 px: a phone sideways; a height, apart from the three above)

/** Where each size class starts, in rem (`compact` starts at 0). */
export const BREAKPOINTS = { regular: 48, wide: 75 } as const;

/**
 * A window lower than this, in rem, is short (`bp(short)`, Tailwind's `short:`): a phone turned
 * sideways (360 px), or one whose keyboard is open. A phone held upright (640 px and up) is not.
 */
export const SHORT_BELOW = 32;

export type SizeClass = "compact" | "regular" | "wide";

/**
 * The size class of a width in CSS pixels. `remPx` is the root's font size: a container query's
 * `rem` follows it, so a view's class switches where the shell's own containers do.
 */
export function sizeClassOf(widthPx: number, remPx = 16): SizeClass {
  const rem = widthPx / (remPx > 0 ? remPx : 16);
  if (rem >= BREAKPOINTS.wide) return "wide";
  if (rem >= BREAKPOINTS.regular) return "regular";
  return "compact";
}

const TOKEN = /\bbp\(\s*([a-z]+)\s*\)/g;

/** Replaces each `bp(<name>)` of a stylesheet with its value in rem (`short` is a height); an unknown name throws. */
export function expandBreakpoints(css: string, file = "a stylesheet"): string {
  return css.replace(TOKEN, (_match, name: string) => {
    if (name === "short") return `${SHORT_BELOW}rem`;
    if (name !== "regular" && name !== "wide") {
      throw new Error(`${file}: unknown breakpoint bp(${name}); known: regular, wide, short`);
    }
    return `${BREAKPOINTS[name]}rem`;
  });
}

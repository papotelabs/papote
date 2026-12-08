// The bounds of an HTML mockup's picture (wiki: Mockups plugin › The picture): its size and how
// many elements are copied. Pure, so the tests check them in Node; picture.ts applies them.

import { MAX_WIDTH } from "../shared/format.ts";

/** The tallest picture, in pixels. */
export const MAX_HEIGHT = 8000;
/** The most elements copied; the rest of the page is left out. */
export const MAX_ELEMENTS = 6000;

/** The picture's width: the page's own, at least the width asked, at most `MAX_WIDTH`; the root clips the rest. */
export function pictureWidth(asked: number, scrollWidth: number): number {
  return Math.ceil(Math.min(MAX_WIDTH, Math.max(asked, scrollWidth)));
}

/** The picture's height: the page's own, at least `minHeight` and 40, at most `MAX_HEIGHT`. */
export function pictureHeight(minHeight: number, ...measured: number[]): number {
  return Math.ceil(Math.min(MAX_HEIGHT, Math.max(minHeight, ...measured, 40)));
}

/** Counts `size` more elements copied, and says whether they still fit under `MAX_ELEMENTS`. */
export function admit(c: { count: number }, size: number): boolean {
  c.count += size;
  return c.count <= MAX_ELEMENTS;
}

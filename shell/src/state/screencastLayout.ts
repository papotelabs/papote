// Where a screencast's picture goes in its box (wiki: Browser plugin › Piece 9 as built): one
// placement, shared by the drawing (ui/lib/screencastDraw.ts), the input relay's mapping of a
// point to the page (screencastInput.ts) and the size the stream asks for. Pure, so it is tested
// without a page.
//
// - `fit`, the person's own tabs: the whole picture, scaled to fit the box, from its top-left
//   corner. The server resizes those pages to the box, so the picture fills it.
// - `width`, an agent's page, which keeps the size its agent set: the picture takes the box's full
//   width, never past the page's own CSS size (a narrower page is centred), and the box scrolls
//   down to the rest of a picture taller than it.

import type { BrowserFrameMeta } from "@bindings/BrowserFrameMeta";
import { streamSizeOf, type StreamSize } from "./screencast";

export type PictureFill = "fit" | "width";

/** A width and a height, in CSS pixels. */
export interface Size {
  width: number;
  height: number;
}

/** Where the picture goes in the box's content, in the box's CSS pixels. */
export interface PageLayout {
  /** Box pixels per page pixel. */
  scale: number;
  x: number;
  y: number;
  width: number;
  height: number;
  /** The height of the box's content: the box's own, or the picture's when it is taller (`width` only). */
  contentHeight: number;
}

/** The page's size in CSS pixels from a frame's meta; `null` without a usable one. */
export function pageSizeOf(meta: BrowserFrameMeta | null | undefined): Size | null {
  if (!meta) return null;
  const width = meta.deviceWidth;
  const height = meta.deviceHeight - meta.offsetTop;
  return Number.isFinite(width) && Number.isFinite(height) && width > 0 && height > 0 ? { width, height } : null;
}

/** Whether two sizes are the same (both absent counts as the same). */
export function sameSize(a: Size | null, b: Size | null): boolean {
  return a === b || (a !== null && b !== null && a.width === b.width && a.height === b.height);
}

/** Places a `page` (CSS pixels) in a `box` (CSS pixels) as `fill` says; `null` for an empty one. */
export function layoutPage(page: Size, box: Size, fill: PictureFill): PageLayout | null {
  if (![page.width, page.height, box.width, box.height].every((n) => n > 0)) return null;
  if (fill === "fit") {
    const scale = Math.min(box.width / page.width, box.height / page.height);
    return { scale, x: 0, y: 0, width: page.width * scale, height: page.height * scale, contentHeight: box.height };
  }
  const scale = Math.min(1, box.width / page.width);
  const width = page.width * scale;
  const height = page.height * scale;
  return { scale, x: (box.width - width) / 2, y: 0, width, height, contentHeight: Math.max(box.height, Math.round(height)) };
}

/**
 * The stream's size for a `box` showing `page` (unknown before the first frame) as `fill` says:
 * the box in `fit` (the person's page follows it); in `width`, the picture as drawn, so a tall
 * page arrives as sharp as it is shown rather than shrunk to the box's height. It changes only
 * with the box or the page's own size, never with a frame of the same page: no restart loop.
 */
export function pictureStreamSize(box: Size, page: Size | null, fill: PictureFill, dpr: number): StreamSize | null {
  const at = fill === "width" && page ? layoutPage(page, box, "width") : null;
  return at ? streamSizeOf(at.width, at.height, dpr) : streamSizeOf(box.width, box.height, dpr);
}

/** The box's client area in CSS pixels, and the screen's `devicePixelRatio`. */
export interface Area extends Size {
  dpr: number;
}

/** What a box of an area asks for: its canvas, its content's height and its stream. */
export interface BoxPlan {
  /** The canvas's size in pixels, its fill, and its pixels per CSS pixel. */
  canvas: { width: number; height: number; fill: PictureFill; ratio: number } | null;
  /** The content's height in CSS pixels in `width` (the canvas's); `null` in `fit`, where the canvas fills the box. */
  contentHeight: number | null;
  stream: StreamSize | null;
}

export function sameArea(a: Area | null, b: Area | null): boolean {
  return a === b || (a !== null && b !== null && sameSize(a, b) && a.dpr === b.dpr);
}

/**
 * The canvas and stream for `area` showing `page` as `fill` says. In `fit`, as it always was: the
 * canvas is the stream's size. In `width`, the canvas covers the box's width and the content's
 * height at the screen's ratio, so the picture is drawn sharp wherever it is scrolled.
 */
export function planBox(area: Area, page: Size | null, fill: PictureFill): BoxPlan {
  if (fill === "fit") {
    const stream = streamSizeOf(area.width, area.height, area.dpr);
    return { canvas: stream ? { width: stream.width, height: stream.height, fill, ratio: 1 } : null, contentHeight: null, stream };
  }
  const stream = pictureStreamSize(area, page, fill, area.dpr);
  if (!stream) return { canvas: null, contentHeight: null, stream: null };
  const ratio = Number.isFinite(area.dpr) && area.dpr > 0 ? area.dpr : 1;
  const at = page ? layoutPage(page, area, fill) : null;
  const contentHeight = at?.contentHeight ?? area.height;
  const side = (css: number) => Math.max(1, Math.round(css * ratio));
  return { canvas: { width: side(area.width), height: side(contentHeight), fill, ratio }, contentHeight, stream };
}

/** A scroll container's vertical state, as the DOM gives it. */
export interface VerticalScroll {
  top: number;
  client: number;
  height: number;
}

/**
 * Whether a wheel turn of `deltaY` scrolls the box rather than the page it shows, while the
 * person holds an agent's page taller than the box: the box first, so the bottom of the picture
 * stays in reach, then the page once the box is at its edge that way (as nested scrollers chain).
 */
export function wheelScrollsBox(deltaY: number, scroll: VerticalScroll): boolean {
  if (!Number.isFinite(deltaY) || deltaY === 0) return false;
  // A pixel of slack: a scaled screen leaves fractions at the ends.
  return deltaY > 0 ? scroll.top + scroll.client < scroll.height - 1 : scroll.top > 1;
}

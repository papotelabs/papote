// The geometry of `ui-capture` (wiki: Screenshot plugin, "3. ui-capture"): the area a drag on the
// veil selects, where the picture is drawn on it, and that area in the picture's own pixels.
// Pure, so it is tested without a page.

/** A rectangle, in CSS pixels of the window or in a picture's own pixels, as the caller says. */
export interface Area {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface Point {
  x: number;
  y: number;
}

/** The size of a picture or a window. */
export interface Size {
  width: number;
  height: number;
}

/** Smaller than this on either side, in CSS pixels, a drag is a click or a slip: the veil stays. */
export const MIN_SIDE = 8;

/** The most pixels a picture may hold: 64 megapixels (wiki: "Limits"); a larger one is scaled down. */
export const MAX_PIXELS = 64_000_000;

/** The rectangle between where a drag started and where it is, whichever way it went. */
export function areaBetween(start: Point, end: Point): Area {
  return {
    x: Math.min(start.x, end.x),
    y: Math.min(start.y, end.y),
    width: Math.abs(end.x - start.x),
    height: Math.abs(end.y - start.y),
  };
}

/** Whether a dragged area is an area rather than a click. */
export function isLargeEnough(area: Area): boolean {
  return area.width >= MIN_SIDE && area.height >= MIN_SIDE;
}

/** The whole of a picture or window: what Enter takes. */
export function wholeOf(size: Size): Area {
  return { x: 0, y: 0, width: size.width, height: size.height };
}

/**
 * Where a picture of `picture`'s size is drawn in a window of `view`'s: as large as fits, its
 * proportions kept, centred. A picture of another shape leaves bars on two sides.
 */
export function fitWithin(picture: Size, view: Size): Area {
  if (picture.width <= 0 || picture.height <= 0) return { x: 0, y: 0, width: 0, height: 0 };
  const scale = Math.min(view.width / picture.width, view.height / picture.height);
  const width = picture.width * scale;
  const height = picture.height * scale;
  return { x: (view.width - width) / 2, y: (view.height - height) / 2, width, height };
}

/** `point`, moved to the nearest place inside `area`: a drag never leaves the picture. */
export function clampTo(point: Point, area: Area): Point {
  return {
    x: Math.min(Math.max(point.x, area.x), area.x + area.width),
    y: Math.min(Math.max(point.y, area.y), area.y + area.height),
  };
}

/**
 * An area dragged on a picture drawn at `shown`, in the picture's own pixels: whole pixels, never
 * outside it, and at least one pixel on each side.
 */
export function inPicturePixels(area: Area, shown: Area, picture: Size): Area {
  if (shown.width <= 0 || shown.height <= 0) return wholeOf(picture);
  const toX = picture.width / shown.width;
  const toY = picture.height / shown.height;
  const x = Math.min(Math.max(Math.round((area.x - shown.x) * toX), 0), picture.width - 1);
  const y = Math.min(Math.max(Math.round((area.y - shown.y) * toY), 0), picture.height - 1);
  return {
    x,
    y,
    width: Math.max(1, Math.min(Math.round(area.width * toX), picture.width - x)),
    height: Math.max(1, Math.min(Math.round(area.height * toY), picture.height - y)),
  };
}

/**
 * The scale to capture a window of `view` CSS pixels at: the screen's density, lowered so the
 * picture holds at most `max` pixels.
 */
export function captureScale(view: Size, density: number, max: number = MAX_PIXELS): number {
  const wanted = Number.isFinite(density) && density > 0 ? density : 1;
  const area = view.width * view.height;
  if (area <= 0) return wanted;
  return Math.min(wanted, Math.sqrt(max / area));
}

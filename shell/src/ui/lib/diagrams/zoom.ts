// The zoom and pan of a drawing (DiagramViewer.tsx), as pure functions: a view is a scale and the
// drawing's top-left offset inside its viewport, in CSS pixels. Zoom runs from 10% to 800%; a
// drawing smaller than its viewport is centred, a larger one is kept from leaving it.

export const MIN_ZOOM = 0.1;
export const MAX_ZOOM = 8;
/** One step of the buttons and the `+`/`-` keys. */
export const ZOOM_STEP = 1.25;
/** Arrow keys pan by this many pixels. */
export const PAN_STEP = 40;

export interface Size { w: number; h: number }
export interface View { scale: number; x: number; y: number }

export const clampScale = (s: number) => Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, s));

/** The scale at which `content` fits `box`; never above `cap` (1 in a document: never wider than drawn). */
export function fitScale(content: Size, box: Size, cap: number): number {
  if (content.w <= 0 || content.h <= 0 || box.w <= 0) return 1;
  const byWidth = box.w / content.w;
  const s = box.h > 0 ? Math.min(byWidth, box.h / content.h) : byWidth;
  return clampScale(Math.min(cap, s));
}

/** Keeps the drawing in its viewport: centred on an axis where it is smaller, else no gap at an edge. */
export function clampView(view: View, content: Size, box: Size): View {
  const axis = (pos: number, size: number, room: number) => {
    const drawn = size * view.scale;
    if (drawn <= room) return (room - drawn) / 2;
    return Math.min(0, Math.max(room - drawn, pos));
  };
  return { scale: view.scale, x: axis(view.x, content.w, box.w), y: axis(view.y, content.h, box.h) };
}

/** The drawing fitted and centred. */
export function fitView(content: Size, box: Size, cap: number): View {
  return clampView({ scale: fitScale(content, box, cap), x: 0, y: 0 }, content, box);
}

/** Zoomed by `factor` around the viewport point (`px`, `py`): what is under it stays under it. */
export function zoomAt(view: View, factor: number, px: number, py: number, content: Size, box: Size): View {
  const scale = clampScale(view.scale * factor);
  const k = scale / view.scale;
  return clampView({ scale, x: px - (px - view.x) * k, y: py - (py - view.y) * k }, content, box);
}

/** Moved by (`dx`, `dy`) pixels. */
export function panBy(view: View, dx: number, dy: number, content: Size, box: Size): View {
  return clampView({ scale: view.scale, x: view.x + dx, y: view.y + dy }, content, box);
}

/** A drawing's own size, from its `viewBox`, else its `width` and `height` in pixels; null when it has neither. */
export function naturalSize(viewBox: string | null, width: string | null, height: string | null): Size | null {
  const box = viewBox?.trim().split(/[\s,]+/).map(Number);
  if (box?.length === 4 && box.every(Number.isFinite) && (box[2] ?? 0) > 0 && (box[3] ?? 0) > 0) {
    return { w: box[2] ?? 0, h: box[3] ?? 0 };
  }
  const px = (v: string | null) => (v !== null && /^\s*[\d.]+(px)?\s*$/.test(v) ? Number.parseFloat(v) : Number.NaN);
  const w = px(width);
  const h = px(height);
  return w > 0 && h > 0 ? { w, h } : null;
}

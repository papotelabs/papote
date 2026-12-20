// `ui-image`'s pointer events (packages/plugin/src/image.ts, `ImageEvents`): what the pointer does on
// the drawn image, turned into points in the image's own pixels and sent only when the view listens.
// A press let go in place is a `click`; the main button moved past the threshold is a drag (`drag`
// at most every 50 ms, then `dragend`, which no `click` follows); any other press that moved past it
// sends nothing; a wheel step is `wheel`, at most every 100 ms. No DOM here beyond the shapes read:
// RemoteImage.tsx wires it; the tests drive it.

import { IMAGE_DRAG_EVERY_MS, IMAGE_DRAG_THRESHOLD, IMAGE_WHEEL_EVERY_MS, type ImageModifiers, type ImagePoint } from "@papote/plugin";

/** Where the image is drawn (its `<img>` box, in CSS pixels) and its natural size. */
export interface ImageGeometry {
  box: { left: number; top: number; width: number; height: number };
  natural: { width: number; height: number };
}

/** What is read of a pointer or wheel event. */
export interface PointerLike {
  clientX: number;
  clientY: number;
  button: number;
  pointerId: number;
  shiftKey: boolean;
  ctrlKey: boolean;
  altKey: boolean;
  metaKey: boolean;
}

export interface WheelLike extends Omit<PointerLike, "button" | "pointerId"> {
  deltaY: number;
}

export interface PointerSink {
  /** Whether the view listens to `name`. */
  listens: (name: string) => boolean;
  emit: (name: string, payload: Record<string, unknown>) => void;
}

const round = (n: number) => Math.round(n * 100) / 100;
const clamp = (n: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, n));

/**
 * The scale (image pixels per CSS pixel) and the offset of the image within its box: drawn with
 * `object-fit: contain`, it may stand centred with room on two sides. Null before it has a size.
 */
function placement(g: ImageGeometry): { scale: number; left: number; top: number } | null {
  const { box, natural } = g;
  if (natural.width <= 0 || natural.height <= 0 || box.width <= 0 || box.height <= 0) return null;
  const shown = Math.min(box.width / natural.width, box.height / natural.height);
  return {
    scale: 1 / shown,
    left: box.left + (box.width - natural.width * shown) / 2,
    top: box.top + (box.height - natural.height * shown) / 2,
  };
}

/** The point under `clientX, clientY` in the image's own pixels, kept within it; null before it has a size. */
export function imagePoint(g: ImageGeometry, clientX: number, clientY: number): ImagePoint | null {
  const p = placement(g);
  if (!p) return null;
  return {
    x: round(clamp((clientX - p.left) * p.scale, 0, g.natural.width)),
    y: round(clamp((clientY - p.top) * p.scale, 0, g.natural.height)),
  };
}

/** How many image pixels one CSS pixel is; 1 before the image has a size. */
export function imageScale(g: ImageGeometry): number {
  return placement(g)?.scale ?? 1;
}

const modifiers = (e: Omit<WheelLike, "deltaY">): ImageModifiers => ({ shift: e.shiftKey, ctrl: e.ctrlKey, alt: e.altKey, meta: e.metaKey });

interface Press {
  pointerId: number;
  button: number;
  clientX: number;
  clientY: number;
  /** It went past the threshold at some point: no `click` then, whether or not a drag could take it. */
  moved: boolean;
  dragging: boolean;
}

/** Whether `e` is past the click threshold from where `p` went down. */
const pastThreshold = (p: Press, e: PointerLike) => Math.hypot(e.clientX - p.clientX, e.clientY - p.clientY) >= IMAGE_DRAG_THRESHOLD;

/** One image's pointer: fed the DOM's events, it sends the view's. `now` is the clock (tests). */
export class ImagePointer {
  private press: Press | null = null;
  private lastDrag = Number.NEGATIVE_INFINITY;
  private lastWheel = Number.NEGATIVE_INFINITY;

  constructor(
    private readonly sink: PointerSink,
    private readonly geometry: () => ImageGeometry | null,
    private readonly now: () => number = Date.now,
  ) {}

  /** Whether the view listens to any pointer event: the image then takes the pointer. */
  active(): boolean {
    return ["click", "drag", "dragend"].some((n) => this.sink.listens(n));
  }

  /** Whether a drag can start: the view listens to `drag` or `dragend`. */
  draggable(): boolean {
    return this.sink.listens("drag") || this.sink.listens("dragend");
  }

  /** Whether a drag is under way. */
  dragging(): boolean {
    return this.press?.dragging === true;
  }

  /** A button went down: answers whether the image should capture the pointer (and the page leave it alone). */
  down(e: PointerLike): boolean {
    if (this.press || !this.active()) return false;
    this.press = { pointerId: e.pointerId, button: e.button, clientX: e.clientX, clientY: e.clientY, moved: false, dragging: false };
    return true;
  }

  move(e: PointerLike): void {
    const p = this.press;
    if (p?.pointerId !== e.pointerId) return;
    // Kept for every press: one that moved is no click, even when it is no drag either.
    if (!p.moved && pastThreshold(p, e)) p.moved = true;
    if (!p.dragging) {
      if (!p.moved || p.button !== 0 || !this.draggable()) return;
      p.dragging = true;
      this.lastDrag = Number.NEGATIVE_INFINITY;
    }
    const t = this.now();
    if (!this.sink.listens("drag") || t - this.lastDrag < IMAGE_DRAG_EVERY_MS) return;
    const payload = this.dragPayload(p, e);
    if (!payload) return;
    this.lastDrag = t;
    this.sink.emit("drag", payload);
  }

  up(e: PointerLike): void {
    const p = this.press;
    if (p?.pointerId !== e.pointerId) return;
    this.press = null;
    if (p.dragging) {
      const payload = this.dragPayload(p, e);
      if (payload) this.sink.emit("dragend", payload);
      return;
    }
    // A press that moved (another button, a view that hears only `click`), or let go far from where
    // it went down, is no click: nothing is sent for it.
    if (p.moved || pastThreshold(p, e)) return;
    const g = this.geometry();
    const at = g ? imagePoint(g, e.clientX, e.clientY) : null;
    if (at) this.sink.emit("click", { ...at, button: p.button, ...modifiers(e) });
  }

  /** The browser took the pointer (a touch turned into a scroll, the window lost it): a drag ends where it was last. */
  cancel(e: PointerLike): void {
    const p = this.press;
    if (p?.pointerId !== e.pointerId) return;
    this.press = null;
    if (!p.dragging) return;
    const payload = this.dragPayload(p, e);
    if (payload) this.sink.emit("dragend", payload);
  }

  /** A wheel turned: answers whether the view took it (the page must not scroll then). */
  wheel(e: WheelLike): boolean {
    if (!this.sink.listens("wheel")) return false;
    if (e.deltaY === 0) return true;
    const t = this.now();
    if (t - this.lastWheel < IMAGE_WHEEL_EVERY_MS) return true;
    const g = this.geometry();
    const at = g ? imagePoint(g, e.clientX, e.clientY) : null;
    if (!at) return true;
    this.lastWheel = t;
    this.sink.emit("wheel", { ...at, deltaY: e.deltaY < 0 ? -1 : 1, ...modifiers(e) });
    return true;
  }

  /** Ends a press without sending anything (the image went away). */
  drop(): void {
    this.press = null;
  }

  private dragPayload(p: Press, e: PointerLike): Record<string, unknown> | null {
    const g = this.geometry();
    const at = g ? imagePoint(g, e.clientX, e.clientY) : null;
    if (!g || !at) return null;
    const scale = imageScale(g);
    return { ...at, dx: round((e.clientX - p.clientX) * scale), dy: round((e.clientY - p.clientY) * scale), ...modifiers(e) };
  }
}

/**
 * Feeds `img`'s pointer and wheel events to `pointer`; `onDragging` follows whether a drag is under
 * way (the cursor). Answers what unhooks it, which drops a press under way and tells the drag over:
 * the image that takes this one's place must not start as dragged. The wheel is heard as not passive,
 * so a view that takes it stops the page from scrolling.
 */
export function wirePointer(img: HTMLElement, pointer: ImagePointer, onDragging: (on: boolean) => void): () => void {
  const down = (e: PointerEvent) => {
    if (!pointer.down(e)) return;
    // No text selection nor the browser's own image drag; the image keeps the pointer while pressed.
    e.preventDefault();
    try { img.setPointerCapture(e.pointerId); } catch { /* a pointer already gone: nothing to hold */ }
  };
  const move = (e: PointerEvent) => {
    pointer.move(e);
    onDragging(pointer.dragging());
  };
  const up = (e: PointerEvent) => {
    pointer.up(e);
    onDragging(false);
  };
  const cancel = (e: PointerEvent) => {
    pointer.cancel(e);
    onDragging(false);
  };
  const wheel = (e: WheelEvent) => {
    if (pointer.wheel(e)) e.preventDefault();
  };
  img.addEventListener("pointerdown", down);
  img.addEventListener("pointermove", move);
  img.addEventListener("pointerup", up);
  img.addEventListener("pointercancel", cancel);
  img.addEventListener("wheel", wheel, { passive: false });
  return () => {
    pointer.drop();
    onDragging(false);
    img.removeEventListener("pointerdown", down);
    img.removeEventListener("pointermove", move);
    img.removeEventListener("pointerup", up);
    img.removeEventListener("pointercancel", cancel);
    img.removeEventListener("wheel", wheel);
  };
}

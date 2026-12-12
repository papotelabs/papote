// Sticky elements in a capture of the window (Screenshot plugin).
// The library draws its copy of the page unscrolled, then restores each scroller's position as a
// shift of what it holds; a sticky element's copy (the Settings sidebar, a table's head) would
// stick where its scroller is at its top, and be carried off with the rest. So each sticky
// element is marked, before the copy, with how far the page moves it from its place in the flow,
// and its copy is made relative and moved that far (`pinStickyCopy`, the library's
// `onCloneEachNode`). The offset maths is pure and tested; the rest needs a page.

import type { Point } from "./area";

/** On a sticky element for the length of a capture: how far the page moves it from where it would be unstuck. */
export const STICKY_OFFSET = "data-capture-sticky-offset";

const SIDES = ["top", "right", "bottom", "left"] as const;
const LOGICAL_INSETS = ["inset-block-start", "inset-block-end", "inset-inline-start", "inset-inline-end"] as const;

/** How far a sticky element is drawn from where it would be unstuck, both boxes as the window has them. */
export function stickyOffset(stuck: Point, unstuck: Point): Point {
  return { x: stuck.x - unstuck.x, y: stuck.y - unstuck.y };
}

export function encodeOffset(offset: Point): string {
  return `${String(offset.x)},${String(offset.y)}`;
}

/** The offset `encodeOffset` wrote, or null for anything else. */
export function decodeOffset(value: string | null): Point | null {
  const parts = (value ?? "").split(",");
  if (parts.length !== 2 || parts.some((p) => p.trim() === "")) return null;
  const [x, y] = parts.map(Number);
  return x !== undefined && y !== undefined && Number.isFinite(x) && Number.isFinite(y) ? { x, y } : null;
}

/** Where `element` would be drawn were it not sticky: in the flow, as `position: relative` with no insets puts it. */
function unstuckPosition(element: HTMLElement): Point {
  const style = element.getAttribute("style");
  element.style.setProperty("position", "relative", "important");
  // Important inline beats the stylesheet's insets, logical ones included.
  for (const side of SIDES) element.style.setProperty(side, "auto", "important");
  const box = element.getBoundingClientRect();
  // Put back in the same task: the browser never paints it unstuck, and nothing around it moves.
  if (style === null) element.removeAttribute("style");
  else element.style.cssText = style;
  return { x: box.x, y: box.y };
}

/**
 * Marks each sticky element under `root` that `copied` keeps with its offset; answers what takes
 * the marks off again.
 */
export function markStickyElements(root: Element, copied: (node: Node) => boolean): () => void {
  const marked: Element[] = [];
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT, {
    acceptNode: (node) => (copied(node) ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_REJECT),
  });
  for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
    if (!(node instanceof HTMLElement) || getComputedStyle(node).position !== "sticky") continue;
    const box = node.getBoundingClientRect();
    node.setAttribute(STICKY_OFFSET, encodeOffset(stickyOffset({ x: box.x, y: box.y }, unstuckPosition(node))));
    marked.push(node);
  }
  return () => { for (const el of marked) el.removeAttribute(STICKY_OFFSET); };
}

/** Makes the copy of a marked sticky element relative, moved as far as the page moves the element. */
export function pinStickyCopy(cloned: Node): void {
  if (!(cloned instanceof HTMLElement)) return;
  const offset = decodeOffset(cloned.getAttribute(STICKY_OFFSET));
  if (offset === null) return;
  cloned.removeAttribute(STICKY_OFFSET);
  cloned.style.setProperty("position", "relative");
  // The copy holds every computed style inline, logical insets beside physical ones: one left
  // behind could win over the offset.
  for (const inset of LOGICAL_INSETS) cloned.style.removeProperty(inset);
  for (const side of SIDES) cloned.style.removeProperty(side);
  cloned.style.setProperty("bottom", "auto");
  cloned.style.setProperty("right", "auto");
  cloned.style.setProperty("top", `${String(offset.y)}px`);
  cloned.style.setProperty("left", `${String(offset.x)}px`);
}

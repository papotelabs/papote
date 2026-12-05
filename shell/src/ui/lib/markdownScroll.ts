// Where a `ui-markdown` is scrolled to, said so it survives a reload of the same text: the
// top-level block at the top edge and the pixels of it hidden above, plus the last heading at or
// above the edge (wiki: Remote rendering, `ui-markdown`). Pure arithmetic on boxes, and the DOM
// reads that feed it.

import type { MarkdownScroll, MarkdownScrollTo } from "@papote/plugin";

/** A block's top and bottom in the scroller's content, in pixels. */
export interface Box {
  top: number;
  bottom: number;
}

/** The block at `scrollTop` (the first whose bottom is below it) and how far into it; 0, 0 when there is none. */
export function placeAt(boxes: readonly Box[], scrollTop: number): { block: number; top: number } {
  let lo = 0;
  let hi = boxes.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    const box = boxes[mid];
    if (box && box.bottom <= scrollTop) lo = mid + 1;
    else hi = mid;
  }
  const box = boxes[Math.min(lo, boxes.length - 1)];
  if (!box) return { block: 0, top: 0 };
  return { block: Math.min(lo, boxes.length - 1), top: Math.max(0, Math.round(scrollTop - box.top)) };
}

/** The scroll position that puts block `block` (clamped) `top` pixels above the edge; null without blocks. */
export function scrollTopOf(boxes: readonly Box[], block: number, top: number): number | null {
  if (boxes.length === 0) return null;
  const index = Math.min(boxes.length - 1, Math.max(0, Math.floor(block)));
  const box = boxes[index];
  return box ? Math.max(0, box.top + top) : null;
}

/** Marks what is not a block of the text (the "cut" note, `data-md-aside` in Markdown.tsx), so it is not counted. */
export const NOT_A_BLOCK = "data-md-aside";

/** The boxes of the document's top-level blocks, in `root`'s scrolled content. */
export function blockBoxes(root: HTMLElement, body: HTMLElement): Box[] {
  const origin = root.getBoundingClientRect().top + root.clientTop - root.scrollTop;
  const boxes: Box[] = [];
  for (const el of Array.from(body.children)) {
    if (el.hasAttribute(NOT_A_BLOCK)) continue;
    const r = el.getBoundingClientRect();
    boxes.push({ top: r.top - origin, bottom: r.bottom - origin });
  }
  return boxes;
}

/** Where `root` is scrolled to; `headings` are the document's headings with their anchors. */
export function placeOf(root: HTMLElement, body: HTMLElement, headings: readonly { el: Element; anchor: string }[]): MarkdownScroll {
  const scrollTop = root.scrollTop;
  const place: MarkdownScroll = placeAt(blockBoxes(root, body), scrollTop);
  const origin = root.getBoundingClientRect().top + root.clientTop;
  let anchor: string | undefined;
  for (const h of headings) {
    if (h.el.getBoundingClientRect().top - origin > 1) break;
    anchor = h.anchor;
  }
  if (anchor !== undefined) place.anchor = anchor;
  return place;
}

/** A `scrollTo` prop as the shell follows it; undefined for anything else. */
export function markdownScrollToOf(value: unknown): MarkdownScrollTo | undefined {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return undefined;
  const v = value as Record<string, unknown>;
  if (typeof v.seq !== "number" || !Number.isFinite(v.seq)) return undefined;
  const out: MarkdownScrollTo = { seq: v.seq };
  if (typeof v.block === "number" && Number.isFinite(v.block)) out.block = v.block;
  if (typeof v.top === "number" && Number.isFinite(v.top)) out.top = v.top;
  if (typeof v.anchor === "string" && v.anchor !== "") out.anchor = v.anchor;
  return out;
}

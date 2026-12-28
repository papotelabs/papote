// Which ends of a box that scrolls sideways hide more of its content (MarkdownTree.tsx's MdTable
// shades them, so a table cut at the edge is seen to go on). The measure is pure (`scrollEdges`);
// `watchScrollEdges` follows a box as it scrolls and as it or its content is resized.

/** Whether content is hidden past the box's start and past its end. */
export interface ScrollEdges {
  start: boolean;
  end: boolean;
}

/** A pixel of slack: a fractional size or zoom leaves the offsets a fraction short of the ends. */
const SLACK = 1;

const NONE: ScrollEdges = { start: false, end: false };

/**
 * The hidden ends of a box scrolled to `scrollLeft`, `scrollWidth` wide in all and showing
 * `clientWidth`. In right-to-left text the offset counts down from 0, so its size is what is read.
 */
export function scrollEdges(scrollLeft: number, scrollWidth: number, clientWidth: number): ScrollEdges {
  const hidden = scrollWidth - clientWidth;
  if (!(hidden > SLACK)) return NONE;
  const from = Math.min(Math.abs(scrollLeft), hidden);
  return { start: from > SLACK, end: hidden - from > SLACK };
}

/**
 * Tells `tell` the hidden ends of `box` now, at each scroll, and when `box` or `content` (what
 * scrolls in it) changes size; only when they change. Answers what stops it. Where the webview has
 * no ResizeObserver, the scrolls alone are followed.
 */
export function watchScrollEdges(box: HTMLElement, content: Element | null, tell: (edges: ScrollEdges) => void): () => void {
  let last = NONE;
  const read = () => {
    const now = scrollEdges(box.scrollLeft, box.scrollWidth, box.clientWidth);
    if (now.start === last.start && now.end === last.end) return;
    last = now;
    tell(now);
  };
  box.addEventListener("scroll", read, { passive: true });
  const sizes = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(read);
  sizes?.observe(box);
  if (content !== null) sizes?.observe(content);
  read();
  return () => {
    box.removeEventListener("scroll", read);
    sizes?.disconnect();
  };
}

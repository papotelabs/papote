// The size class of a plugin view's slot, from the slot's own width (wiki: UI component
// guidelines, "3. Width"; Remote rendering, `size` of `init`). The view gets the class, never pixels.

import { sizeClassOf, type SizeClass } from "../../styles/breakpoints";

/** How long the width must hold still before a new class is told (a drag of the splitter). */
export const SIZE_DEBOUNCE_MS = 150;

/** The root's font size in px: what a container query's `rem` measures in. */
function remPx(): number {
  const px = Number.parseFloat(getComputedStyle(document.documentElement).fontSize);
  return Number.isFinite(px) && px > 0 ? px : 16;
}

/**
 * Watches `el`'s inline size and calls `onClass` with its size class: at once for the first
 * measure (so the view's first `init` has it), then after the width holds still for
 * `SIZE_DEBOUNCE_MS`. A width of 0 (the slot hidden, `display: none`) tells nothing. Returns the stop.
 */
export function observeSizeClass(el: Element, onClass: (size: SizeClass) => void): () => void {
  if (typeof ResizeObserver !== "function") return () => undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let told: SizeClass | undefined;
  const tell = (size: SizeClass) => {
    if (size === told) return;
    told = size;
    onClass(size);
  };
  /** The slot's width as it is now (a callback's entry may be older than the settled layout), 0 while hidden. */
  const widthNow = () => el.getBoundingClientRect().width;
  const settle = () => {
    clearTimeout(timer);
    timer = setTimeout(() => {
      const width = widthNow();
      if (width > 0) tell(sizeClassOf(width, remPx()));
    }, SIZE_DEBOUNCE_MS);
  };
  const observer = new ResizeObserver((entries) => {
    const entry = entries.at(-1);
    if (!entry) return;
    const width = entry.contentBoxSize[0]?.inlineSize ?? entry.contentRect.width;
    if (width <= 0) return;
    // The first measure is told at once (the view's first `init` has it); it may be taken before the
    // layout settles, so a settled re-measure always follows, whatever the observer says next.
    if (told === undefined) tell(sizeClassOf(width, remPx()));
    settle();
  });
  observer.observe(el);
  return () => {
    clearTimeout(timer);
    observer.disconnect();
  };
}

/**
 * The element whose width gives a view its size class: what `sizeFrom` finds (a top-bar item's
 * bar), else the view's own frame; none for a `compact` slot without `sizeFrom` (the status bar),
 * whose class is always `compact`.
 */
export function sizeTargetOf<E>(frame: E, compact: boolean, sizeFrom?: (frame: E) => Element | null): E | Element | null {
  if (sizeFrom) return sizeFrom(frame) ?? frame;
  return compact ? null : frame;
}

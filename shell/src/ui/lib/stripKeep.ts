// The current tab of a strip (`ui-tabs`, Tabs.tsx) kept clear of the fade when the strip's own
// box changes width after the tab was shown: its first layout settling (a header's actions measured,
// its meta giving way, MetaRoom.tsx), a window or pane narrowed, a "+" come or gone. Only while the
// person leaves it in view: once they scroll the strip so the current tab is not whole in view, it
// is left there until they bring it back themselves or another tab becomes the current one.
// Bringing it back moves the strip's scroll only, never a width, so nothing loops with what
// measures the strip (MetaRoom's spacer).

import { reveal } from "./stripScroll";

export interface StripKeep {
  /** The strip itself scrolled to show `tab` (from `before`, its scroll then): the current tab, or one the arrows focused. */
  shown(tab: HTMLElement, before: number): void;
  stop(): void;
}

/** Whether `tab` is whole in the strip's view, give or take a pixel (the scroll is whole pixels, a box is not). */
function wholeIn(strip: HTMLElement, tab: HTMLElement): boolean {
  const s = strip.getBoundingClientRect();
  const t = tab.getBoundingClientRect();
  return t.left >= s.left - 1 && t.right <= s.right + 1;
}

/** Follows `strip`'s width; `current` finds its current tab as drawn now. Where there is no ResizeObserver, it does nothing. */
export function keepCurrent(strip: HTMLElement, current: () => HTMLElement | null): StripKeep {
  /** Whether the current tab is to be kept in view: false once the person scrolled it away. */
  let keep = true;
  /** The scroll the strip itself last set, so the scroll event it causes is not taken for the person's. */
  let ours: number | null = null;
  let width = strip.getBoundingClientRect().width;
  const settle = (before: number) => { ours = strip.scrollLeft === before ? null : strip.scrollLeft; };
  const onScroll = () => {
    const mine = ours !== null && Math.abs(strip.scrollLeft - ours) < 1;
    ours = null;
    if (mine) return;
    const tab = current();
    keep = tab === null || wholeIn(strip, tab);
  };
  const onResize = () => {
    const now = strip.getBoundingClientRect().width;
    if (now === width) return;
    width = now;
    const tab = current();
    if (!keep || !tab) return;
    const before = strip.scrollLeft;
    reveal(strip, tab);
    settle(before);
  };
  const sizes = typeof ResizeObserver === "function" ? new ResizeObserver(onResize) : null;
  sizes?.observe(strip);
  strip.addEventListener("scroll", onScroll, { passive: true });
  return {
    shown: (tab, before) => {
      settle(before);
      const now = current();
      keep = now === null || now === tab || wholeIn(strip, now);
    },
    stop: () => {
      sizes?.disconnect();
      strip.removeEventListener("scroll", onScroll);
    },
  };
}

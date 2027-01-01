// A scroll box that keeps its place under its owner's `keep` name (useKept.ts): its offsets are
// kept as the person scrolls (300 ms after the last move), and put back when it is drawn again
// or shows another item. The content often arrives after the box (a view loads its rows): the
// place is tried at once, then each time the content changes or resizes, until it is reached, the
// person scrolls, presses or types in the box, or SCROLL_RESTORE_MS passes. Then it gives up,
// wherever it got. A component that does not scroll itself (a commit list in a region) keeps the
// place of its nearest scrolling ancestor (`nearest`).

import { createEffect, on, onCleanup, onMount, untrack, type Accessor } from "solid-js";
import { useKept } from "./useKept";

/** How long the kept place is tried while the content is not tall (or wide) enough yet. */
export const SCROLL_RESTORE_MS = 5000;

export interface ScrollOffsets {
  top: number;
  left: number;
}

/** Kept offsets read back: two finite numbers, at least 0. */
export function readOffsets(value: unknown): ScrollOffsets | undefined {
  const v = value as { top?: unknown; left?: unknown } | null;
  const ok = (n: unknown): n is number => typeof n === "number" && Number.isFinite(n) && n >= 0;
  return typeof v === "object" && v !== null && ok(v.top) && ok(v.left) ? { top: v.top, left: v.left } : undefined;
}

/** What is read and set of the box: an element's, or a test's. */
export interface ScrollBox {
  scrollTop: number;
  scrollLeft: number;
  readonly scrollHeight: number;
  readonly scrollWidth: number;
  readonly clientHeight: number;
  readonly clientWidth: number;
}

/** Scrolls `box` toward `to` as far as its content allows; true once it is there: no retry needed. */
export function scrollTowards(box: ScrollBox, to: ScrollOffsets): boolean {
  const maxTop = Math.max(0, box.scrollHeight - box.clientHeight);
  const maxLeft = Math.max(0, box.scrollWidth - box.clientWidth);
  box.scrollTop = Math.min(to.top, maxTop);
  box.scrollLeft = Math.min(to.left, maxLeft);
  return maxTop >= to.top && maxLeft >= to.left;
}

export interface RestoreDeps {
  /** Calls `retry` when the content may have grown; answers what stops it. */
  watch: (retry: () => void) => () => void;
  /** Runs `fn` after `ms`; answers what cancels it. */
  later: (fn: () => void, ms: number) => () => void;
}

/** A restore under way: `stop` gives up (the person scrolled); `active` while it still tries. */
export interface Restore {
  stop(): void;
  active(): boolean;
}

/** Brings `box` to `to`: now, then at each `watch` retry until reached, stopped, or SCROLL_RESTORE_MS passes. */
export function restoreScroll(box: ScrollBox, to: ScrollOffsets, deps: RestoreDeps): Restore {
  if (scrollTowards(box, to)) return { stop: () => undefined, active: () => false };
  let trying = true;
  let unwatch = (): void => undefined;
  let cancel = (): void => undefined;
  const stop = () => {
    if (!trying) return;
    trying = false;
    unwatch();
    cancel();
  };
  unwatch = deps.watch(() => { if (trying && scrollTowards(box, to)) stop(); });
  cancel = deps.later(stop, SCROLL_RESTORE_MS);
  return { stop, active: () => trying };
}

/** The content's changes and resizes, as `watch` of {@link RestoreDeps}. */
function domDeps(el: HTMLElement): RestoreDeps {
  return {
    watch(retry) {
      const mutations = new MutationObserver(retry);
      mutations.observe(el, { childList: true, subtree: true, characterData: true });
      const sizes = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(retry);
      sizes?.observe(el);
      for (const child of Array.from(el.children)) sizes?.observe(child);
      return () => {
        mutations.disconnect();
        sizes?.disconnect();
      };
    },
    later(fn, ms) {
      const timer = setTimeout(fn, ms);
      return () => { clearTimeout(timer); };
    },
  };
}

/** What the person does that ends a restore: their scroll wins. */
const PERSON = ["wheel", "pointerdown", "keydown", "touchstart"] as const;

const SCROLLS = new Set(["auto", "scroll"]);

/** `el` when it scrolls (its overflow is auto or scroll, either way), else its nearest ancestor that does; null for none. */
export function scrollerOf(el: HTMLElement): HTMLElement | null {
  for (let n: HTMLElement | null = el; n !== null && n !== document.body; n = n.parentElement) {
    const style = getComputedStyle(n);
    if (SCROLLS.has(style.overflowY) || SCROLLS.has(style.overflowX)) return n;
  }
  return null;
}

export interface KeptScrollOptions {
  /**
   * The element does not scroll itself (a commit list inside a region): the place kept is that of
   * its nearest scrolling ancestor ({@link scrollerOf}), found once it is mounted.
   */
  nearest?: boolean;
}

/** The `ref` to give the box; `stop` gives up a restore under way (the owner scrolled it: it wins). */
export type KeptScrollRef = ((el: HTMLElement) => void) & { stop: () => void };

/**
 * Keeps the scroll place of the element given to the answered `ref` under `keep` (a component's own
 * prop, see useKept.ts), or of its nearest scrolling ancestor with `nearest`. With no name nothing
 * is stored.
 */
export function useKeptScroll(keep: Accessor<string | undefined>, options: KeptScrollOptions = {}): KeptScrollRef {
  const [offsets, setOffsets] = useKept<ScrollOffsets | null>(keep, "scroll", null, readOffsets, { continuous: true });
  let box: HTMLElement | undefined;
  let restoring: Restore | null = null;
  const stopRestoring = () => {
    restoring?.stop();
    restoring = null;
  };
  onCleanup(stopRestoring);
  const onScroll = () => {
    // Its own moves while it restores are not the person's.
    if (box === undefined || restoring?.active() === true) return;
    const top = Math.round(box.scrollTop);
    const left = Math.round(box.scrollLeft);
    setOffsets(top === 0 && left === 0 ? null : { top, left });
  };
  /** Listens to `el` until this component goes (an ancestor outlives it). */
  const attach = (el: HTMLElement) => {
    box = el;
    el.addEventListener("scroll", onScroll, { passive: true });
    for (const type of PERSON) el.addEventListener(type, stopRestoring, { passive: true });
    onCleanup(() => {
      el.removeEventListener("scroll", onScroll);
      for (const type of PERSON) el.removeEventListener(type, stopRestoring);
    });
  };
  let mounted: HTMLElement | undefined;
  // Before the restore below, so the ancestor is known when it first runs.
  if (options.nearest === true) onMount(() => {
    const scroller = mounted === undefined ? null : scrollerOf(mounted);
    if (scroller !== null) attach(scroller);
  });
  createEffect(on(keep, () => {
    stopRestoring();
    const to = untrack(offsets);
    if (box !== undefined && to !== null) restoring = restoreScroll(box, to, domDeps(box));
  }));
  const ref = (el: HTMLElement) => {
    if (options.nearest === true) mounted = el;
    else attach(el);
  };
  return Object.assign(ref, { stop: stopRestoring });
}

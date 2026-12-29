// Where the toast stack stands at regular width and up (bellLook.ts, STACK): at the top right, 8 px
// under the head of the right pane shown (the conversations panel's list, an open conversation, the
// new-conversation form, Activity, a plugin's pane), its end edge 12 px inside that pane's and never
// past the pane bar, no wider than the pane leaves room for. With no pane shown (the panel
// collapsed, Settings), it stands under the top bar and any strip below it, clear of the pane bar.
//
// Each pane head (`anchorToasts`) and each bar above the page (`toastsBelow`: the top bar, the
// connection and safe-mode strips) is registered by its `ref` and measured as its size changes; a
// head or bar coming or going measures again (a strip appearing shifts the head down without
// resizing it), and so do the window's resizes and the panel collapsing or opening. What is found
// goes on the stack itself (`placeToasts`) as `--toast-top`, `--toast-end` and `--toast-room`, so a
// drag of the splitter restyles the stack alone. At compact width the stack reads none of them: it
// stays at the bottom, above the composer (toastFloor.ts).

import { createEffect, on, onCleanup } from "solid-js";
import { collapsed } from "../../state/layout";
import { afterPanelMotion } from "../../state/motion";

/** The space between the head's bottom (or the bars') and the newest toast. */
export const TOP_GAP = 8;
/** The space between the stack's end edge and the pane's (or the pane bar's), and at its start. */
export const END_GAP = 12;

export interface Edges {
  readonly top: number;
  readonly bottom: number;
  readonly left: number;
  readonly right: number;
}

/** In CSS px: the newest toast's top, the stack's distance from the window's end edge, the width it may take. */
export interface ToastPlace {
  top: number;
  end: number;
  room: number;
}

export interface PlaceInput {
  /** The shown pane's head; null: no pane is shown. */
  head: Edges | null;
  /** The bars above the page that are shown. */
  bars: readonly Edges[];
  /** The pane bar, when shown. */
  rail: Edges | null;
  /** The window's width. */
  width: number;
  rtl: boolean;
}

/**
 * Where the stack goes: under the head, lined up with its pane's end edge; else under the bars;
 * null when neither is on the page (the stack keeps its own defaults). The pane's width, not its
 * place, sets the room, so a pane still sliding in does not squeeze the toasts.
 */
export function placeOf(o: PlaceInput): ToastPlace | null {
  const fromEnd = (b: Edges) => (o.rtl ? b.left : o.width - b.right);
  const railEnd = o.rail === null ? 0 : (o.rtl ? o.rail.right : o.width - o.rail.left);
  if (o.head !== null) {
    const end = Math.max(fromEnd(o.head), railEnd) + END_GAP;
    return { top: o.head.bottom + TOP_GAP, end, room: Math.max(0, o.head.right - o.head.left - 2 * END_GAP) };
  }
  if (o.bars.length === 0) return null;
  const end = railEnd + END_GAP;
  return { top: Math.max(...o.bars.map((b) => b.bottom)) + TOP_GAP, end, room: Math.max(0, o.width - end - END_GAP) };
}

const heads = new Set<HTMLElement>();
const bars = new Set<HTMLElement>();
let stack: HTMLElement | null = null;
let queued = false;

/** An element's box while it is drawn; null when hidden (its pane steps aside) or gone. */
function edgesOf(el: Element | null): Edges | null {
  if (el?.isConnected !== true) return null;
  const r = el.getBoundingClientRect();
  return r.width > 0 && r.height > 0 ? r : null;
}

/** The head of the right pane shown: one in a pane of the frame's grid (never a page's own head), drawn, the panel open. */
function shownHead(): Edges | null {
  if (collapsed()) return null;
  for (const el of heads) {
    const box = el.closest("[data-frame-shell] > aside") === null ? null : edgesOf(el);
    if (box !== null) return box;
  }
  return null;
}

/** Measures the page and sets (or clears) the stack's place. */
export function applyToastPlace(): void {
  if (stack === null) return;
  const place = placeOf({
    head: shownHead(),
    bars: [...bars].map(edgesOf).filter((b): b is Edges => b !== null),
    rail: edgesOf(document.querySelector('[data-frame-shell] > [data-rail="right"]')),
    width: document.documentElement.clientWidth || window.innerWidth,
    rtl: getComputedStyle(stack).direction === "rtl",
  });
  const style = stack.style;
  if (place === null) {
    for (const name of ["--toast-top", "--toast-end", "--toast-room"]) style.removeProperty(name);
    return;
  }
  style.setProperty("--toast-top", `${String(Math.round(place.top))}px`);
  style.setProperty("--toast-end", `${String(Math.round(place.end))}px`);
  style.setProperty("--toast-room", `${String(Math.round(place.room))}px`);
}

/** Measures once the page has taken in what just changed (a node coming or going), once however many asked. */
function schedule(): void {
  if (queued) return;
  queued = true;
  queueMicrotask(() => {
    queued = false;
    applyToastPlace();
  });
}

function watch(set: Set<HTMLElement>, el: HTMLElement): void {
  if (typeof ResizeObserver === "undefined") return;
  const observer = new ResizeObserver(applyToastPlace);
  set.add(el);
  observer.observe(el);
  schedule();
  onCleanup(() => {
    observer.disconnect();
    set.delete(el);
    schedule();
  });
}

/** A right pane's head, as its `ref`: the stack stands under it while its pane is shown. */
export function anchorToasts(el: HTMLElement): void {
  watch(heads, el);
}

/** A bar above the page (the top bar, a strip under it), as its `ref`: with no pane shown, the stack stands under the lowest. */
export function toastsBelow(el: HTMLElement): void {
  watch(bars, el);
}

/** The stack, as its `ref`: given its place now, and again as the window and the panel change. */
export function placeToasts(el: HTMLElement): void {
  stack = el;
  const resized = () => { applyToastPlace(); };
  window.addEventListener("resize", resized);
  // Collapsing leaves at once; opening is measured again once the pane has slid in.
  createEffect(on(collapsed, () => { applyToastPlace(); afterPanelMotion(applyToastPlace); }, { defer: true }));
  schedule();
  onCleanup(() => {
    window.removeEventListener("resize", resized);
    if (stack === el) stack = null;
  });
}

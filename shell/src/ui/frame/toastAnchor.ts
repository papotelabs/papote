// Measures where the toast stack stands at regular width and up (bellLook.ts, STACK), in the corner
// the person chose (`toastPosition`, toastPlace.ts for the arithmetic). The right panes' side: 8 px
// under the head of the pane shown (the conversations panel's list, an open conversation, the
// new-conversation form, Activity, a plugin's pane), 12 px inside that pane's outer edge and never
// past the pane bar, no wider than the pane leaves room for; with no pane shown (the panel
// collapsed, Settings), under the top bar and any strip below it, clear of the pane bar. The other
// side: under the bars, clear of the navigation on that edge (Settings' list, the workspace's tabs rail, a tab's pane rail; a
// rail laid as a row above a narrow page counts as a bar).
//
// Each pane head (`anchorToasts`), each bar above the page (`toastsBelow`: the top bar, the
// connection and safe-mode strips) and each navigation column (`toastsBeside`) is registered by
// its `ref` and measured as its size changes; one coming or going measures again (a strip appearing
// shifts the head down without resizing it), and so do the window's resizes, the panel collapsing
// or opening, a composer changing (toastFloor.ts) and the chosen corner. What is found goes on the
// stack itself (`placeToasts`) as `--toast-top`, `--toast-x`, `--toast-room` and `--toast-floor`,
// so a drag of the splitter restyles the stack alone. At compact width the stack reads only
// `--toast-floor`: it stays at the bottom, full width, above the composer.

import { createEffect, on, onCleanup } from "solid-js";
import { collapsed } from "../../state/layout";
import { afterPanelMotion } from "../../state/motion";
import { notificationPrefs } from "../../state/notificationPrefs";
import { composerBoxes, onComposersChange } from "./toastFloor";
import { floorOf, placeOf, sideOf, type Edges } from "./toastPlace";

const heads = new Set<HTMLElement>();
const bars = new Set<HTMLElement>();
const navs = new Set<HTMLElement>();
let stack: HTMLElement | null = null;
let queued = false;

/** An element's box while it is drawn; null when hidden (its pane steps aside) or gone. */
function edgesOf(el: Element | null): Edges | null {
  if (el?.isConnected !== true) return null;
  const r = el.getBoundingClientRect();
  return r.width > 0 && r.height > 0 ? r : null;
}

const drawn = (els: Iterable<HTMLElement>): Edges[] => [...els].map(edgesOf).filter((b): b is Edges => b !== null);

/**
 * How a navigation is laid, as its own look says with `--toast-nav` at the width that changes it
 * (its shape does not tell: a search leaves Settings' column shorter than it is wide): `beside` the
 * page, a column, when unset; `above` it, a row that stays; `none`, a row that scrolls away.
 */
function navsLaid(lay: "beside" | "above"): Edges[] {
  return drawn([...navs].filter((el) => (getComputedStyle(el).getPropertyValue("--toast-nav").trim() || "beside") === lay));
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

function setPx(style: CSSStyleDeclaration, name: string, px: number | null): void {
  if (px === null) style.removeProperty(name);
  else style.setProperty(name, `${String(Math.round(px))}px`);
}

/** The stack's span across, inside its padding; all of the window while it is hidden (the bell open). */
function spanOf(el: HTMLElement): { left: number; right: number } {
  const r = el.getBoundingClientRect();
  if (r.width <= 0) return { left: -Infinity, right: Infinity };
  const cs = getComputedStyle(el);
  return { left: r.left + (parseFloat(cs.paddingLeft) || 0), right: r.right - (parseFloat(cs.paddingRight) || 0) };
}

/** Measures the page and sets (or clears) the stack's place, then the floor under its span. */
export function applyToastPlace(): void {
  if (stack === null) return;
  const place = placeOf({
    side: sideOf(notificationPrefs.toastPosition),
    head: shownHead(),
    bars: [...drawn(bars), ...navsLaid("above")],
    rail: edgesOf(document.querySelector('[data-frame-shell] > [data-rail="right"]')),
    navs: navsLaid("beside"),
    width: document.documentElement.clientWidth || window.innerWidth,
  });
  const style = stack.style;
  setPx(style, "--toast-top", place?.top ?? null);
  setPx(style, "--toast-x", place?.x ?? null);
  setPx(style, "--toast-room", place?.room ?? null);
  const floor = floorOf(composerBoxes(), window.innerHeight, spanOf(stack));
  setPx(style, "--toast-floor", floor > 0 ? floor : null);
}

onComposersChange(applyToastPlace);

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

/** A right pane's head, as its `ref`: the stack on its side stands under it while its pane is shown. */
export function anchorToasts(el: HTMLElement): void {
  watch(heads, el);
}

/** A bar above the page (the top bar, a strip under it), as its `ref`: the stack stands under the lowest, unless under a head. */
export function toastsBelow(el: HTMLElement): void {
  watch(bars, el);
}

/** A navigation column on the page's edge (Settings' list, the workspace's tabs rail, a tab's pane rail), as its `ref`: the stack on its side keeps clear of it. */
export function toastsBeside(el: HTMLElement): void {
  watch(navs, el);
}

/** The stack, as its `ref`: given its place now, and again as the window, the panel and the chosen corner change. */
export function placeToasts(el: HTMLElement): void {
  stack = el;
  const resized = () => { applyToastPlace(); };
  window.addEventListener("resize", resized);
  // Collapsing leaves at once; opening is measured again once the pane has slid in.
  createEffect(on(collapsed, () => { applyToastPlace(); afterPanelMotion(applyToastPlace); }, { defer: true }));
  // Another corner: measured once the stack stands there (its side is drawn before this runs).
  createEffect(on(() => notificationPrefs.toastPosition, applyToastPlace, { defer: true }));
  schedule();
  onCleanup(() => {
    window.removeEventListener("resize", resized);
    if (stack === el) stack = null;
  });
}

// What the library's overlays share (Menu, Popover, Tooltip; Dialog is a native modal): drawn in a
// layer above the page, they take focus when they open, the topmost closes on Escape or on a
// press outside it, and focus goes back to what had it (wiki: Remote rendering, "What the Files
// UI needs"). The caller owns `open`; positions follow the anchor on scroll and resize.

import { createEffect, createSignal, on, onCleanup, type Accessor } from "solid-js";
import type { ClosePayload, Placement } from "@papote/plugin";
import { place, placeBeside, type Box } from "../../plugins/placement";

/** The open overlays, innermost last: Escape closes the last only. */
const stack: object[] = [];

export interface OverlayOptions {
  open: Accessor<boolean>;
  panel: Accessor<HTMLElement | undefined>;
  /** Presses on it do not count as outside (the button that opened the overlay toggles it). */
  anchor: Accessor<HTMLElement | undefined>;
  close: (reason: ClosePayload["reason"]) => void;
  /** Moves focus into the panel once it is drawn. */
  focusIn: (panel: HTMLElement) => void;
}

/**
 * Whether a native modal dialog is open above `panel` (one that does not hold it): that dialog
 * takes Escape and presses, so an overlay it covers neither closes nor steals them (a workspace
 * menu's Rename dialog opened over the workspace list).
 */
function coveredByModal(panel: HTMLElement | undefined): boolean {
  for (const dialog of document.querySelectorAll("dialog[open]")) {
    if (dialog.matches(":modal") && !(panel && dialog.contains(panel))) return true;
  }
  return false;
}

/**
 * Marks a field that takes Escape itself while it has something to undo (its suggestions open, a
 * filter's text to empty): the overlay around it then leaves that Escape to it, and closes on the next.
 */
export const OWN_ESCAPE = "data-own-escape";

const ownsEscape = (target: EventTarget | null): boolean => target instanceof Element && target.getAttribute(OWN_ESCAPE) === "true";

/** Wires focus, Escape and outside presses for one overlay while it is open. */
export function useOverlay(o: OverlayOptions): void {
  const me = {};
  let returnTo: Element | null = null;
  /** The frame that moves focus in: dropped if the overlay closes or goes before it comes. */
  let frame = 0;
  const onDown = (e: PointerEvent) => {
    const t = e.target;
    if (!(t instanceof Node)) return;
    if (o.panel()?.contains(t) || o.anchor()?.contains(t)) return;
    if (coveredByModal(o.panel())) return;
    // A press in an overlay opened above this one is not outside this one.
    if (stack.at(-1) !== me && t instanceof Element && t.closest("[data-overlay]")) return;
    o.close("outside");
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.key !== "Escape" || stack.at(-1) !== me || coveredByModal(o.panel()) || ownsEscape(e.target)) return;
    e.preventDefault();
    e.stopPropagation();
    o.close("escape");
  };
  const leave = () => {
    if (frame !== 0) cancelAnimationFrame(frame);
    frame = 0;
    const i = stack.indexOf(me);
    if (i >= 0) stack.splice(i, 1);
    document.removeEventListener("pointerdown", onDown, true);
    document.removeEventListener("keydown", onKey, true);
  };
  createEffect(
    on(o.open, (open, was) => {
      if (open) {
        returnTo = document.activeElement;
        stack.push(me);
        document.addEventListener("pointerdown", onDown, true);
        document.addEventListener("keydown", onKey, true);
        // Its owner may read a <Show> value that is gone once closed (a submenu's `focus`).
        frame = requestAnimationFrame(() => {
          frame = 0;
          const panel = o.panel();
          if (panel && o.open()) o.focusIn(panel);
        });
      } else if (was === true) {
        leave();
        giveFocusBack(returnTo);
        returnTo = null;
      }
    }),
  );
  onCleanup(leave);
}

/** Focus goes back to what had it, if it is still there and focus is not already elsewhere. */
function giveFocusBack(to: Element | null): void {
  const now = document.activeElement;
  const lost = now === null || now === document.body || !now.isConnected;
  if (to instanceof HTMLElement && to.isConnected && (lost || now.closest("[data-overlay]"))) to.focus();
}

/**
 * The panel's place, recomputed when it opens, when it changes size, and on scroll or resize
 * (once per frame). `null` until measured: draw the panel hidden until then. `fit`: beside the
 * anchor without covering it, with the height it may take (placement.ts `placeBeside`).
 */
export function usePosition(
  open: Accessor<boolean>,
  panel: Accessor<HTMLElement | undefined>,
  anchor: Accessor<Box | null>,
  placement: Accessor<Placement>,
  gap = 4,
  fit: Accessor<boolean> = () => false,
): Accessor<{ left: number; top: number; maxHeight?: number } | null> {
  const [pos, setPos] = createSignal<{ left: number; top: number; maxHeight?: number } | null>(null);
  let frame = 0;
  const measure = () => {
    frame = 0;
    const p = panel();
    const a = anchor();
    if (!p || !a || !open()) return;
    const view = { width: window.innerWidth, height: window.innerHeight };
    if (!fit()) {
      setPos(place(a, { width: p.offsetWidth, height: p.offsetHeight }, view, placement(), gap));
      return;
    }
    // Capped, its whole height is what it scrolls through; above its anchor, it stays under the top bar.
    const bar = document.querySelector("[data-topbar]")?.getBoundingClientRect().bottom ?? 0;
    const size = { width: p.offsetWidth, height: p.scrollHeight + p.offsetHeight - p.clientHeight };
    setPos(placeBeside(a, size, { ...view, top: bar }, placement().endsWith("end") ? "end" : "start", gap));
  };
  const soon = () => { if (frame === 0) frame = requestAnimationFrame(measure); };
  createEffect(() => {
    const p = panel();
    if (!open() || !p) {
      setPos(null);
      return;
    }
    anchor();
    placement();
    soon();
    const resized = new ResizeObserver(soon);
    resized.observe(p);
    window.addEventListener("resize", soon);
    window.addEventListener("scroll", soon, true);
    onCleanup(() => {
      resized.disconnect();
      window.removeEventListener("resize", soon);
      window.removeEventListener("scroll", soon, true);
      if (frame !== 0) cancelAnimationFrame(frame);
      frame = 0;
    });
  });
  return pos;
}

/** An element's box in the window, or null. */
export function boxOf(el: Element | undefined): Box | null {
  if (!el) return null;
  const r = el.getBoundingClientRect();
  return { left: r.left, top: r.top, width: r.width, height: r.height };
}

/**
 * The first element in `panel` that takes focus, or the panel itself. A popover's own Close
 * (`data-overlay-close`, for touch) is skipped: focus starts on its content, a picker's filter.
 */
export function focusFirst(panel: HTMLElement): void {
  const first = panel.querySelector<HTMLElement>(
    "button:not([disabled]):not([data-overlay-close]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex='-1'])",
  );
  (first ?? panel).focus();
}

/** Where an overlay is drawn: in the open modal dialog that holds `near` (the only part of the page not inert then), or on the page. */
export function layerFor(near: Element | undefined): Node {
  return near?.closest("dialog[open]") ?? document.body;
}

/** A menu's items that take focus. */
export const MENU_ITEMS = '[role^="menuitem"]:not([disabled])';

/** Arrow keys, Home and End move among a menu's items; Tab leaves (and closes) it. */
export function menuKeys(e: KeyboardEvent & { currentTarget: HTMLElement }, close: () => void): void {
  const items = [...e.currentTarget.querySelectorAll<HTMLElement>(MENU_ITEMS)];
  if (items.length === 0) return;
  const at = items.indexOf(document.activeElement as HTMLElement);
  const go = (i: number) => {
    e.preventDefault();
    items[(i + items.length) % items.length]?.focus();
  };
  switch (e.key) {
    case "ArrowDown":
      go(at + 1);
      return;
    case "ArrowUp":
      go(at < 0 ? -1 : at - 1);
      return;
    case "Home":
      go(0);
      return;
    case "End":
      go(-1);
      return;
    case "Tab":
      close();
      return;
  }
}

// A click on a pushed notification, in the service worker: an open Papote window is focused and
// told (the page opens the entry as the bell does: marked read, its toast gone), else a window is
// opened at the entry's place. Only a place on this origin is ever opened. Pure: the worker's
// clients are given (sw.ts).

import { parseShow, showAddress } from "../state/showLink";
import { PUSH_CLICK, pushClickOf, type PushClick } from "./message";

/** What the worker's `clients` give of a window. */
export interface WindowLike {
  url: string;
  focused: boolean;
  visibilityState: string;
  /** "top-level", or a frame: a frame of the page is never the one told. */
  frameType?: string;
  focus(): Promise<unknown>;
  postMessage(message: unknown): void;
}

export interface ClickDeps {
  /** The worker's origin (`self.location.origin`). */
  origin: string;
  /** The windows of this origin, controlled or not. */
  windows(): Promise<readonly WindowLike[]>;
  openWindow(url: string): Promise<unknown>;
}

/**
 * The absolute address a new window opens at for `href` (a route or a `show:` link, checked
 * already): on `origin` only; Home for anything that would leave it.
 */
export function placeUrl(href: string, origin: string): string {
  const show = parseShow(href);
  const path = show === null ? href : showAddress(show);
  try {
    const url = new URL(path, origin);
    if (url.origin === origin) return url.href;
  } catch {
    // Not an address: Home.
  }
  return new URL("/", origin).href;
}

function sameOrigin(url: string, origin: string): boolean {
  try {
    return new URL(url).origin === origin;
  } catch {
    return false;
  }
}

/** The window told of a click: the focused one, else a visible one, else the first; top-level and on this origin. */
export function windowFor(windows: readonly WindowLike[], origin: string): WindowLike | null {
  const own = windows.filter((w) => (w.frameType === undefined || w.frameType === "top-level") && sameOrigin(w.url, origin));
  return own.find((w) => w.focused) ?? own.find((w) => w.visibilityState === "visible") ?? own[0] ?? null;
}

/**
 * Opens what the clicked notification leads to. `data` is what the push put on it (a click
 * message); anything else leads Home. A window that cannot be focused is still told: the page opens
 * the entry when it comes in front.
 */
export async function openFromClick(deps: ClickDeps, data: unknown): Promise<void> {
  const click: PushClick = pushClickOf(data) ?? { type: PUSH_CLICK, id: null, href: "/" };
  const target = windowFor(await deps.windows(), deps.origin);
  if (target === null) {
    await deps.openWindow(placeUrl(click.href, deps.origin));
    return;
  }
  try {
    await target.focus();
  } catch {
    // Focus refused: the message still goes.
  }
  target.postMessage(click);
}

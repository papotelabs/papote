// The shell's one right-click listener, started by main.tsx before anything is drawn (the boot
// screen included): the WebView's own menu never shows. A right-click, the Menu key or Shift+F10
// that no component took (it calls preventDefault when it opens its own menu) goes to the opener
// ContextMenuHost.tsx sets, which draws the menu that answers for it, or nothing.
//
// In a dev build, Shift+right-click still gives the WebView's menu, for the devtools' Inspect.
//
// In the desktop app, a mouse right-click in a field that checks spelling first asks the app about
// the word under the caret (spelling.ts): the shell's menu opens with its suggestions first.

import { isMenuKey } from "./menuKey";
import type { Spelling, SpellingMenus } from "./spelling";
import { pressCounts } from "./trustedPress";

export type MenuOpener = (target: Element, via: "mouse" | "key", at: { x: number; y: number }, spelling?: Spelling | null) => void;

let opener: MenuOpener | null = null;
let spelling: SpellingMenus | null = null;

/** Sets the spelling suggestions (the desktop app's), or none. */
export function setSpelling(s: SpellingMenus | null): void {
  spelling = s;
}

/** Sets who opens the shell's menus (ContextMenuHost), or none; answers a function that unsets it. */
export function setMenuOpener(o: MenuOpener): () => void {
  opener = o;
  return () => { if (opener === o) opener = null; };
}

/**
 * Opens the shell's menu for `target` as a right-click there would, for a component that took the
 * event itself (it called `preventDefault`): the terminal, whose Shift right-click must open the
 * menu even where the dev build keeps Shift for the WebView's own.
 */
export function openMenuFor(target: Element, via: "mouse" | "key", at: { x: number; y: number }): void {
  opener?.(target, via, at);
}

/**
 * How long after a Menu key press its `contextmenu` event may still come (Windows sends it on the
 * key's release): the press already opened a menu, or chose to open none.
 */
const KEY_EVENT_MS = 1000;

let started = false;

export function startContextMenus(dev: boolean = import.meta.env.DEV): void {
  if (started) return;
  started = true;
  let keyAt = -Infinity;
  // Bubbling, on the window: a component's own menu has had its turn.
  window.addEventListener("contextmenu", (e) => {
    // A script's right-click opens nothing once plugin code shares the window: a menu it opened
    // under the pointer could catch the person's next press (trustedPress.ts).
    if (!pressCounts(e)) {
      e.preventDefault();
      return;
    }
    const byKey = performance.now() - keyAt < KEY_EVENT_MS;
    if (dev && e.shiftKey && !byKey) return;
    const own = e.defaultPrevented;
    e.preventDefault();
    if (!own && !byKey && spelling?.wants(e.target) === true && e.target instanceof Element) {
      // The word's suggestions first, then the menu (at once when it is spelled right).
      const target = e.target;
      const at = { x: e.clientX, y: e.clientY };
      void spelling.lookup(target).then((found) => {
        if (opener) opener(target, "mouse", at, found);
        else found?.done();
      });
      return;
    }
    if (own || byKey) return;
    if (e.target instanceof Element) opener?.(e.target, "mouse", { x: e.clientX, y: e.clientY });
  });
  // Seen first, before any component stops it: its contextmenu event is then not a right-click.
  // The person's own key only: a script's would hold back their right-click for a second.
  window.addEventListener("keydown", (e) => { if (isMenuKey(e) && pressCounts(e)) keyAt = performance.now(); }, true);
  window.addEventListener("keydown", (e) => {
    if (!isMenuKey(e) || e.defaultPrevented || !opener || !pressCounts(e)) return;
    e.preventDefault();
    const target = document.activeElement ?? document.body;
    const r = target.getBoundingClientRect();
    opener(target, "key", { x: r.left, y: target === document.body ? 0 : r.bottom });
  });
}

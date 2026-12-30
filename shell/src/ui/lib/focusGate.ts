// The one rule for a focus move a plugin's view asks for (wiki: Remote rendering, "Menus, keys and
// focus"): a field's `autoFocus`, a tab's `editing`, a terminal's `autoFocus`, and the `focus` and
// `select` commands of the code editor and the terminal. A view runs whenever its worker likes, so
// without this a status item or a card could take the focus from the Composer or a Decline reason
// in the middle of a word, and the rest of the typing would reach the view (or a shell session).
//
// A view may move the focus only when:
// - the focus is already inside the view's root, or on nothing (`body`);
// - the person pressed a key or a pointer inside the view's root less than GESTURE_MS ago;
// - the person's key ran the view's plugin's command less than GESTURE_MS ago, the view is in the
//   tab or a pane, and the focus is not in a text field the person moved to since (noteCommandKey);
// - the element is in an open `<dialog>` (a `ui-dialog` is modal: the rest of the page is inert,
//   so its field takes the focus when it opens).
// Otherwise the request is dropped. The shell's own fields are not views and are not gated.

import { isTextField } from "../../keys/typing";

/** How long after the person's own key or pointer inside a view the view may still move the focus. */
export const GESTURE_MS = 1000;

let lastGesture: { target: EventTarget | null; at: number } | null = null;

/** Notes the person's key or pointer press (exported for tests, which cannot make trusted events). */
export function noteGesture(target: EventTarget | null, at = performance.now()): void {
  lastGesture = { target, at };
}

/** Forgets the last gesture and command key (tests). */
export function forgetGesture(): void {
  lastGesture = null;
  byCommand = null;
}

/** The person's key that ran a plugin's command, with where the focus was then. */
let byCommand: { plugin: string; at: number; active: Element | null } | null = null;

/**
 * Notes that the person's own key (a trusted keydown, KeymapHost) ran `plugin`'s command: its views
 * in the tab and its panes may move the focus for GESTURE_MS, whichever root the person pressed in
 * (the Review screen's `/` pressed in the tab's diff focuses the filter of its pane).
 */
export function noteCommandKey(plugin: string, at = performance.now()): void {
  byCommand = { plugin, at, active: document.activeElement };
}

/** Where a plugin's view may take the focus after its command's key: its tab and its panes, never a card or a status item. */
const COMMAND_PLACES = '[data-slot="shell.tab"], [data-pane]';

/**
 * Whether the key that ran a command lets the view under `root` move the focus now: the same
 * plugin's view, in the tab or a pane, within GESTURE_MS, and no text field the person moved to
 * since would lose the focus.
 */
function commandAllows(root: Element, active: Element): boolean {
  const g = byCommand;
  if (g === null || performance.now() - g.at >= GESTURE_MS) return false;
  if (root.closest("[data-view][data-plugin]")?.getAttribute("data-plugin") !== g.plugin) return false;
  if (root.closest(COMMAND_PLACES) === null) return false;
  return active === g.active || !isTextField(active);
}

const onGesture = (e: Event) => {
  if (e.isTrusted) noteGesture(e.target);
};

if (typeof document !== "undefined") {
  // Capture: seen before a handler of the page stops the event.
  document.addEventListener("pointerdown", onGesture, true);
  document.addEventListener("keydown", onGesture, true);
}

/**
 * Whether a view whose root is `root` may move the focus to `el` now. A view with no root drawn
 * yet may take the focus only from nothing.
 */
export function viewMayFocus(el: Element, root: Element | null | undefined): boolean {
  if (el.closest("dialog[open]")) return true;
  const active = document.activeElement;
  if (active === null || active === document.body || active === document.documentElement) return true;
  if (!root) return false;
  if (root.contains(active)) return true;
  if (commandAllows(root, active)) return true;
  if (lastGesture === null || !(lastGesture.target instanceof Node) || !root.contains(lastGesture.target)) return false;
  return performance.now() - lastGesture.at < GESTURE_MS;
}

/** Runs `focus`, a view's request to focus `el`, only when viewMayFocus allows it; answers whether it ran. */
export function focusForView(el: Element, root: Element | null | undefined, focus: () => void): boolean {
  if (!viewMayFocus(el, root)) return false;
  focus();
  return true;
}

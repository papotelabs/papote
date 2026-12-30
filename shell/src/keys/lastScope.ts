// Where a key goes when the focus is on nothing (`body`): a view that redraws replaces the element
// the person had focused (the Review screen's Skip button, its diff text), and the focus falls to
// the page, outside every scope, so the view's single-key commands (v, n, j, k) stopped there. Such
// a key resolves in the scope the person was last in, while an element of that scope is still drawn
// and seen (compared by name: the view's nodes are new), else in the scope of the main tab's view.
// Only for character keys: Delete, Enter, F2 or the arrows never fire a `list` or plugin command
// with nothing focused (Files' Delete deletes a file). `editor`, `list` and `palette` are never
// fallen back to: their keys need the focus in them. KeymapHost asks it after the modal check.

import { parseRoute } from "../state/routes";
import { typesCharacter } from "./chord";
import { scopeChain } from "./keymap";

/** Scopes never fallen back to. */
const NEEDS_FOCUS = new Set(["editor", "list", "palette", "global"]);

/** The work area: the shown main tab's page (WorkArea.tsx, PluginTabPage.tsx). */
const MAIN_ID = "work-area";

let last: { scope: string; place: string } | null = null;

/** The tab of the workspace an address shows, as one string: another tab or workspace is another place. */
function placeOf(pathname: string): string {
  const route = parseRoute(pathname);
  return route.name === "workspace" ? `w/${route.slug}/${route.tab ?? ""}` : route.name;
}

/** The innermost scope around `el` that a key may fall back to. */
function fallbackScope(el: Element): string | null {
  return scopeChain(el).find((s) => !NEEDS_FOCUS.has(s)) ?? null;
}

/**
 * Notes where the person focused or pressed (`focusin`, `pointerdown`): its scope becomes the last
 * one, or none when it is in no scope that may be fallen back to.
 */
export function noteScope(target: EventTarget | null, pathname: string): void {
  const scope = target instanceof Element ? fallbackScope(target) : null;
  last = scope === null ? null : { scope, place: placeOf(pathname) };
}

/** Forgets the last scope (tests). */
export function forgetScope(): void {
  last = null;
}

/** Whether `el`, the key's target, is no element of the page's own: the focus is on nothing. */
export function onNothing(el: Element | null): boolean {
  return el === null || el === document.body || el === document.documentElement;
}

/** Drawn, shown (a box), and not in an inert part of the page. */
function seen(el: Element): boolean {
  return el.getClientRects().length > 0 && el.closest("[inert]") === null;
}

/** The first element seen inside `within` whose scope passes `ok`. */
function scopeElement(within: ParentNode, ok: (scope: string) => boolean): Element | null {
  for (const el of within.querySelectorAll<HTMLElement>("[data-key-scope]")) {
    const scope = el.dataset.keyScope;
    if (scope !== undefined && ok(scope) && seen(el)) return el;
  }
  return null;
}

/**
 * The scopes a key `press` (canonical) pressed with the focus on nothing resolves in, innermost
 * first, ending with `global`; null when it falls back to none (not a character key, no last scope
 * still seen and no main view with a scope). The last scope is forgotten once on another tab.
 */
export function fallbackChain(press: string, pathname: string): string[] | null {
  if (!typesCharacter(press)) return null;
  if (last !== null && last.place !== placeOf(pathname)) last = null;
  const wanted = last?.scope;
  const fromLast = wanted === undefined ? null : scopeElement(document, (s) => s === wanted);
  const main = document.getElementById(MAIN_ID);
  const el = fromLast ?? (main ? scopeElement(main, (s) => !NEEDS_FOCUS.has(s)) : null);
  if (el === null) return null;
  return scopeChain(el).filter((s) => s === "global" || !NEEDS_FOCUS.has(s));
}

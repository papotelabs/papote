// Right-click menus. Two ways for a component to have one:
//
// 1. Declared (the default for new code): `contextMenu(el, provider)`, usually from a `ref`:
//
//      <div ref={(el) => { contextMenu(el, (facts) => [
//        { id: "open", label: t("open"), icon: "folder-open", run: open },
//        "separator",
//        { id: "copy", label: t("copy"), items: [ { id: "path", label: t("path"), run: copyPath } ] },
//      ]); }} />
//
//    The shell's one listener (ContextMenuHost.tsx) opens it on a right-click, the Menu key or
//    Shift+F10 anywhere inside `el`, at the pointer or below the focused element, and draws it
//    with the library's Menu (MenuEntries.tsx). The provider runs at that moment, outside any
//    tracking scope: read the current state in it. The innermost element that declares a menu
//    and answers items wins; `null` or `[]` passes the event to the next one out. Between an
//    element's own menu and the next one out sit the defaults (menuResolve.ts): editable text
//    (Undo, Redo | Cut, Copy, Paste | Select all) and links (Open link, Copy link). Selected text
//    anywhere in the window (the click need not be on it) puts Copy (and Select all in a
//    `data-select-scope`) before whatever menu wins; `facts.selection` is that text. A selection
//    in a field or contenteditable (their own edit menu copies it) or under `data-no-selection-copy`
//    (secrets, the log widget) gives none: its anchor and focus decide, not the click.
// 2. Own: a component that draws its own Menu (a SelectList's `onMenu`, `menuTriggers` below)
//    calls `preventDefault` on the event; the shell's listener then leaves it alone. The library's
//    Menu opened at a point (`at`) starts with the same Copy and a line (Menu.tsx), so an own menu
//    gets it with no work; one opened from an anchor (a button's dropdown) does not.
//
// Anything else gets no menu: the WebView's own never shows (in a dev build, Shift+right-click
// still gives it, for Inspect).

import type { JSX } from "solid-js";
import { isMenuKey } from "./menuKey";

/** An action of a menu. */
export interface MenuAction {
  /** Its `data-menu-item`, for tests and links. */
  id: string;
  label: string;
  /** A Lucide name. */
  icon?: string;
  /** Shown only, at the end of the row (`Ctrl Z`): `keyLabel` of plugins/keys.ts writes them. */
  keys?: string;
  /** A second, quieter line (why it is disabled). */
  detail?: string;
  danger?: boolean;
  disabled?: boolean;
  /** Set for a check item (`menuitemcheckbox`), the mark shown when true. */
  checked?: boolean;
  run: () => void;
}

/** An item that opens a menu beside it: on hover, a click, Enter or →. */
export interface MenuSubmenu {
  id: string;
  label: string;
  icon?: string;
  disabled?: boolean;
  items: readonly MenuEntry[];
}

/** A line between groups. */
export const SEPARATOR = "separator";

export type MenuEntry = MenuAction | MenuSubmenu | typeof SEPARATOR;

/** What a provider learns of the right-click that asks it. */
export interface MenuFacts {
  /** The element under the pointer (or focused, for the Menu key). */
  target: Element;
  via: "mouse" | "key";
  /** Where the menu opens, in window pixels. */
  at: { x: number; y: number };
  /** The selected text the event is on, or "" (Copy is added for it already). */
  selection: string;
}

/** Answers the menu's entries at the moment it opens; null or none: the next element out decides. */
export type MenuProvider = (facts: MenuFacts) => readonly MenuEntry[] | null | undefined;

const providers = new WeakMap<Element, MenuProvider>();

/**
 * Declares `el`'s right-click menu (see the top of this file). Calling it again replaces it;
 * it goes with the element.
 */
export function contextMenu(el: Element, provider: MenuProvider): void {
  providers.set(el, provider);
  if ("dataset" in el) (el.dataset as DOMStringMap).contextMenu = "";
}

/** The menu `el` declared, if any. */
export function providerOf(el: Element): MenuProvider | undefined {
  return providers.get(el);
}

export function isSubmenu(e: MenuEntry): e is MenuSubmenu {
  return e !== SEPARATOR && "items" in e;
}

/**
 * The entries as drawn: no separator at either end or twice in a row, no empty submenu, so a
 * provider may build its groups with conditions and not count them.
 */
export function tidy(entries: readonly MenuEntry[]): MenuEntry[] {
  const out: MenuEntry[] = [];
  for (const e of entries) {
    if (e === SEPARATOR) {
      if (out.length > 0 && out.at(-1) !== SEPARATOR) out.push(e);
      continue;
    }
    if (isSubmenu(e)) {
      const items = tidy(e.items);
      if (items.length > 0) out.push({ ...e, items });
      continue;
    }
    out.push(e);
  }
  if (out.at(-1) === SEPARATOR) out.pop();
  return out;
}

export type OpenItemMenu<E extends HTMLElement> = (at: { x: number; y: number }, from: E) => boolean;

/**
 * What opens an item's own right-click menu, for an element that draws its Menu itself and is
 * not a SelectList row (which has `onMenu`): a right-click opens it at the pointer, the Menu key
 * or Shift+F10 below the focused element. `open` answers whether it opened one: when it did not,
 * the next menu out (or none) takes the event. Used by the header's tabs (Topbar.tsx) and the
 * workspace menu's items (ui/workspace/). New code declares its menu with `contextMenu` instead.
 */
export function menuTriggers<E extends HTMLElement>(open: OpenItemMenu<E>): {
  onContextMenu: JSX.EventHandler<E, MouseEvent>;
  onKeyDown: JSX.EventHandler<E, KeyboardEvent>;
} {
  return {
    onContextMenu: (e) => {
      if (open({ x: e.clientX, y: e.clientY }, e.currentTarget)) e.preventDefault();
    },
    onKeyDown: (e) => {
      if (!isMenuKey(e)) return;
      const r = e.currentTarget.getBoundingClientRect();
      if (open({ x: r.left, y: r.bottom }, e.currentTarget)) e.preventDefault();
    },
  };
}

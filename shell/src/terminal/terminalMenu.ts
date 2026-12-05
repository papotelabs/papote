// The terminal's right-click menu (wiki: Terminal widget, "Selection and copy"; UI component
// guidelines, "Right-click menus"): Copy, Paste | Select all, Find | Clear, with Open link and
// Copy link first over a link. It is the shell's menu (contextMenu.ts, ContextMenuHost.tsx),
// declared on the box xterm draws in. A right-click never pastes. With mouse reporting on, a plain
// right-click is the program's and opens nothing; Shift right-click opens the menu. The Menu key
// and Shift F10 open it at the cursor. The items call what the keys already do: copy and paste
// are clipboardControl.ts's, links follow a Ctrl click's rule (linkProvider.ts's `activateLink`).

import type { TerminalLinkEvent } from "@papote/plugin";
import { keyLabel, onMac } from "../plugins/keys";
import { SEPARATOR, contextMenu, type MenuEntry } from "../ui/lib/contextMenu";
import { openMenuFor } from "../ui/lib/contextMenuListener";
import { cellOf } from "./fit";
import { t } from "./strings";

/** What the menu shows depends on: read when it opens. */
export interface TerminalMenuFacts {
  /** Text is selected (Copy is greyed otherwise). */
  selection: boolean;
  /** A paste reaches the program now (Paste is greyed otherwise: a viewer, a session not live). */
  canPaste: boolean;
  /** The link under the pointer, or null (always null when opened by a key). */
  link: TerminalLinkEvent | null;
}

/** What the items do. */
export interface TerminalMenuOps {
  copy(): void;
  paste(): void;
  selectAll(): void;
  clear(): void;
  find(): void;
  openLink(link: TerminalLinkEvent): void;
  copyLink(text: string): void;
}

/** A link as it reads in the output: the address, or the path with its line and column. */
export function linkText(link: TerminalLinkEvent): string {
  if (link.kind === "url") return link.href;
  if (link.line === undefined) return link.path;
  return link.col === undefined ? `${link.path}:${link.line}` : `${link.path}:${link.line}:${link.col}`;
}

/** The menu's entries; ids are `term.*` (each row's `data-menu-item`). */
export function terminalMenuEntries(f: TerminalMenuFacts, ops: TerminalMenuOps, mac = onMac()): MenuEntry[] {
  const link = f.link;
  const linkItems: MenuEntry[] = link
    ? [
        { id: "term.link.open", label: t("term.menu.openLink"), run: () => { ops.openLink(link); } },
        { id: "term.link.copy", label: t("term.menu.copyLink"), run: () => { ops.copyLink(linkText(link)); } },
        SEPARATOR,
      ]
    : [];
  return [
    ...linkItems,
    { id: "term.copy", label: t("term.menu.copy"), keys: keyLabel("Mod+Shift+C", mac), disabled: !f.selection, run: () => { ops.copy(); } },
    { id: "term.paste", label: t("term.menu.paste"), keys: keyLabel("Mod+Shift+V", mac), disabled: !f.canPaste, run: () => { ops.paste(); } },
    SEPARATOR,
    { id: "term.selectAll", label: t("term.menu.selectAll"), run: () => { ops.selectAll(); } },
    { id: "term.find", label: t("term.menu.find"), keys: keyLabel("Mod+Shift+F", mac), run: () => { ops.find(); } },
    SEPARATOR,
    { id: "term.clear", label: t("term.menu.clear"), run: () => { ops.clear(); } },
  ];
}

/**
 * What a right-click on the terminal does: `program` (mouse reporting on, no Shift: the program
 * has the click, no menu), `self` (Shift: the widget opens the menu itself, since a dev build keeps
 * Shift right-click for the WebView's own), `shell` (the shell's listener opens it as anywhere).
 */
export function rightClickRoute(e: { shiftKey: boolean }, mouseReporting: boolean): "program" | "self" | "shell" {
  if (e.shiftKey) return "self";
  return mouseReporting ? "program" : "shell";
}

/** The cursor's place on the screen, as xterm's buffer gives it. */
export interface CursorCells {
  cursorX: number;
  /** From the top of the live screen (`baseY`). */
  cursorY: number;
  baseY: number;
  viewportY: number;
  rows: number;
}

/**
 * Where a menu opened by a key sits: below the cursor's cell, in window pixels. A cursor scrolled
 * out of view puts it at the top or the bottom row.
 */
export function cursorPoint(screen: { left: number; top: number }, cell: { width: number; height: number }, c: CursorCells): { x: number; y: number } {
  const row = Math.min(Math.max(c.baseY + c.cursorY - c.viewportY, 0), c.rows - 1);
  return { x: screen.left + c.cursorX * cell.width, y: screen.top + (row + 1) * cell.height };
}

/** Below the cursor of the xterm drawn in `host`; below `host`'s top left when it cannot be measured. */
export function cursorAt(host: HTMLElement, term: { cols: number; rows: number; buffer: { active: Omit<CursorCells, "rows"> } }): { x: number; y: number } {
  const screen = host.querySelector(".xterm-screen");
  const cell = cellOf(screen, { cols: term.cols, rows: term.rows });
  const box = (screen ?? host).getBoundingClientRect();
  if (!cell) return { x: box.left, y: box.top };
  const { cursorX, cursorY, baseY, viewportY } = term.buffer.active;
  return cursorPoint(box, cell, { cursorX, cursorY, baseY, viewportY, rows: term.rows });
}

/** How long a key's own `contextmenu` event may follow it (Windows sends it on the key's release). */
const KEY_EVENT_MS = 1000;

export interface TerminalMenuDeps {
  /** Whether a program asked for the mouse (xterm's `modes.mouseTrackingMode` is not `none`). */
  mouseReporting(): boolean;
  facts(): Omit<TerminalMenuFacts, "link">;
  ops: TerminalMenuOps;
  now?: () => number;
}

export function createTerminalMenu(deps: TerminalMenuDeps) {
  const now = deps.now ?? (() => performance.now());
  let hovered: TerminalLinkEvent | null = null;
  let keyAt = -Infinity;

  const entries = (via: "mouse" | "key"): MenuEntry[] =>
    terminalMenuEntries({ ...deps.facts(), link: via === "mouse" ? hovered : null }, deps.ops);

  /** A right-click on the terminal: the program's, the widget's to open, or the shell's. */
  const onContextMenu = (e: Pick<MouseEvent, "shiftKey" | "clientX" | "clientY" | "target" | "preventDefault">) => {
    if (now() - keyAt < KEY_EVENT_MS) return; // the Menu key's own event: its menu is open already
    const route = rightClickRoute(e, deps.mouseReporting());
    if (route === "shell") return;
    e.preventDefault();
    if (route === "self" && e.target instanceof Element) openMenuFor(e.target, "mouse", { x: e.clientX, y: e.clientY });
  };

  return {
    /** The link under the pointer (linkProvider.ts's `hovered`). */
    hover: (link: TerminalLinkEvent | null) => { hovered = link; },
    entries,
    onContextMenu,
    /** The Menu key or Shift F10 on the terminal: the menu opens at `at` (below the cursor). */
    openByKey: (target: Element, at: { x: number; y: number }) => {
      keyAt = now();
      openMenuFor(target, "key", at);
    },
    /** Declares the menu on `host` and listens for its right-clicks; answers the unbinding. */
    bind: (host: HTMLElement): (() => void) => {
      contextMenu(host, (f) => entries(f.via));
      // xterm's helper textarea is a text field to the shell; inside the terminal it is not.
      host.dataset.menuOwnsFields = "";
      host.addEventListener("contextmenu", onContextMenu);
      return () => { host.removeEventListener("contextmenu", onContextMenu); };
    },
  };
}

export type TerminalMenu = ReturnType<typeof createTerminalMenu>;

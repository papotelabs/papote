// The terminal's right-click menu (wiki: Terminal widget, "Selection and copy"): the items with and
// without a selection, a paste and a link; that a right-click never pastes; with mouse reporting on,
// a plain right-click is the program's and Shift right-click opens the menu; the Menu key's menu
// sits below the cursor and has no link items; its own `contextmenu` event opens nothing twice.

import type { TerminalLinkEvent } from "@papote/plugin";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { isSubmenu, tidy, type MenuAction, type MenuEntry } from "../src/ui/lib/contextMenu";
import { setMenuOpener } from "../src/ui/lib/contextMenuListener";
import { menuAt } from "../src/ui/lib/menuResolve";
import { createTerminalMenu, cursorPoint, linkText, rightClickRoute, terminalMenuEntries, type TerminalMenuOps } from "../src/terminal/terminalMenu";

const URL_LINK: TerminalLinkEvent = { kind: "url", href: "https://example.com/a", at: 3 };
const PATH_LINK: TerminalLinkEvent = { kind: "path", path: "src/main.rs", resolved: "shell/src/main.rs", line: 4, col: 2, at: 7 };

function ops(): TerminalMenuOps & { calls: string[] } {
  const calls: string[] = [];
  return {
    calls,
    copy: () => { calls.push("copy"); },
    paste: () => { calls.push("paste"); },
    selectAll: () => { calls.push("selectAll"); },
    clear: () => { calls.push("clear"); },
    find: () => { calls.push("find"); },
    openLink: (l) => { calls.push(`open:${l.kind}`); },
    copyLink: (text) => { calls.push(`copyLink:${text}`); },
  };
}

/** The rows as drawn: labels, `|` for a separator, `(off)` after a disabled one. */
function rows(entries: readonly MenuEntry[]): string[] {
  return tidy(entries).map((e) => (e === "separator" ? "|" : isSubmenu(e) ? e.label : `${e.label}${e.disabled === true ? " (off)" : ""}`));
}

function action(entries: readonly MenuEntry[], id: string): MenuAction {
  const found = entries.find((e): e is MenuAction => e !== "separator" && !isSubmenu(e) && e.id === id);
  if (!found) throw new Error(`no ${id}`);
  return found;
}

describe("the items", () => {
  it("without a selection: Copy is greyed, no link items", () => {
    expect(rows(terminalMenuEntries({ selection: false, canPaste: true, link: null }, ops(), false)))
      .toEqual(["Copy (off)", "Paste", "|", "Select all", "Find", "|", "Clear"]);
  });

  it("with a selection: Copy is on, and shows Ctrl Shift C, not Ctrl C", () => {
    const entries = terminalMenuEntries({ selection: true, canPaste: true, link: null }, ops(), false);
    expect(rows(entries)).toEqual(["Copy", "Paste", "|", "Select all", "Find", "|", "Clear"]);
    expect(action(entries, "term.copy").keys).toBe("Ctrl Shift C");
    expect(action(entries, "term.paste").keys).toBe("Ctrl Shift V");
    expect(action(entries, "term.find").keys).toBe("Ctrl Shift F");
  });

  it("over a link: Open link and Copy link come first", () => {
    expect(rows(terminalMenuEntries({ selection: false, canPaste: true, link: URL_LINK }, ops(), false)))
      .toEqual(["Open link", "Copy link", "|", "Copy (off)", "Paste", "|", "Select all", "Find", "|", "Clear"]);
  });

  it("greys Paste where a paste cannot reach the program (a viewer)", () => {
    expect(rows(terminalMenuEntries({ selection: true, canPaste: false, link: null }, ops(), false))).toContain("Paste (off)");
  });

  it("each item calls its own action", () => {
    const o = ops();
    const entries = terminalMenuEntries({ selection: true, canPaste: true, link: PATH_LINK }, o, false);
    for (const id of ["term.copy", "term.paste", "term.selectAll", "term.find", "term.clear", "term.link.open", "term.link.copy"]) action(entries, id).run();
    expect(o.calls).toEqual(["copy", "paste", "selectAll", "find", "clear", "open:path", "copyLink:src/main.rs:4:2"]);
  });

  it("Copy link copies the link as written: the address, the path with its line and column", () => {
    expect(linkText(URL_LINK)).toBe("https://example.com/a");
    expect(linkText({ kind: "path", path: "a.ts", at: 1 })).toBe("a.ts");
    expect(linkText({ kind: "path", path: "a.ts", line: 9, at: 1 })).toBe("a.ts:9");
    expect(linkText(PATH_LINK)).toBe("src/main.rs:4:2");
  });
});

describe("a right-click", () => {
  it("goes to the shell's menu, and never pastes", () => {
    expect(rightClickRoute({ shiftKey: false }, false)).toBe("shell");
  });

  it("with mouse reporting on is the program's; Shift opens the menu", () => {
    expect(rightClickRoute({ shiftKey: false }, true)).toBe("program");
    expect(rightClickRoute({ shiftKey: true }, true)).toBe("self");
  });
});

describe("the menu controller", () => {
  let opened: { via: string; at: { x: number; y: number } }[];
  let unset: () => void;
  beforeEach(() => {
    vi.stubGlobal("Element", class FakeElement { readonly fake = true; });
    opened = [];
    unset = setMenuOpener((_t, via, at) => { opened.push({ via, at }); });
  });
  afterEach(() => { unset(); vi.unstubAllGlobals(); });

  function setup(mouseReporting: boolean) {
    const o = ops();
    let clock = 0;
    const menu = createTerminalMenu({
      mouseReporting: () => mouseReporting,
      facts: () => ({ selection: false, canPaste: true }),
      ops: o,
      now: () => clock,
    });
    const click = (shiftKey: boolean) => {
      const target: unknown = new (globalThis as unknown as { Element: new () => object }).Element();
      let prevented = false;
      menu.onContextMenu({ shiftKey, clientX: 10, clientY: 20, target: target as EventTarget, preventDefault: () => { prevented = true; } });
      return prevented;
    };
    return { menu, o, click, tick: (ms: number) => { clock += ms; } };
  }

  it("leaves a plain right-click to the shell's listener, and pastes nothing", () => {
    const { click, o } = setup(false);
    expect(click(false)).toBe(false);
    expect(opened).toEqual([]);
    expect(o.calls).toEqual([]);
  });

  it("with mouse reporting on: a plain right-click opens no menu and is kept from the WebView", () => {
    const { click, o } = setup(true);
    expect(click(false)).toBe(true);
    expect(opened).toEqual([]);
    expect(o.calls).toEqual([]);
  });

  it("Shift right-click opens the menu at the pointer, mouse reporting on or off", () => {
    expect(setup(true).click(true)).toBe(true);
    expect(setup(false).click(true)).toBe(true);
    expect(opened).toEqual([{ via: "mouse", at: { x: 10, y: 20 } }, { via: "mouse", at: { x: 10, y: 20 } }]);
  });

  it("the hovered link is offered to a right-click, not to the Menu key", () => {
    const { menu } = setup(false);
    menu.hover(URL_LINK);
    expect(rows(menu.entries("mouse"))[0]).toBe("Open link");
    expect(rows(menu.entries("key"))).not.toContain("Open link");
    menu.hover(null);
    expect(rows(menu.entries("mouse"))).not.toContain("Open link");
  });

  it("the Menu key opens once: its own contextmenu event that follows is ignored", () => {
    const { menu, click, tick } = setup(true);
    menu.openByKey({} as Element, { x: 5, y: 6 });
    expect(click(true)).toBe(false);
    expect(opened).toEqual([{ via: "key", at: { x: 5, y: 6 } }]);
    tick(1500);
    expect(click(true)).toBe(true);
    expect(opened).toHaveLength(2);
  });
});

describe("the Menu key's place", () => {
  const screen = { left: 100, top: 50 };
  const cell = { width: 8, height: 16 };
  it("sits below the cursor's cell", () => {
    expect(cursorPoint(screen, cell, { cursorX: 3, cursorY: 2, baseY: 0, viewportY: 0, rows: 24 })).toEqual({ x: 124, y: 98 });
  });
  it("follows a scrolled view, and stays on screen when the cursor is out of it", () => {
    expect(cursorPoint(screen, cell, { cursorX: 0, cursorY: 2, baseY: 100, viewportY: 90, rows: 24 })).toEqual({ x: 100, y: 50 + 13 * 16 });
    expect(cursorPoint(screen, cell, { cursorX: 0, cursorY: 20, baseY: 100, viewportY: 0, rows: 24 })).toEqual({ x: 100, y: 50 + 24 * 16 });
  });
});

describe("the helper textarea inside the terminal", () => {
  class FakeField { readonly fake = "field"; }
  class FakeEl { readonly fake = "element"; }
  beforeEach(() => {
    vi.stubGlobal("HTMLTextAreaElement", FakeField);
    vi.stubGlobal("HTMLInputElement", class { readonly fake = "input"; });
    vi.stubGlobal("HTMLElement", FakeEl);
    vi.stubGlobal("HTMLAnchorElement", class { readonly fake = "anchor"; });
  });
  afterEach(() => { vi.unstubAllGlobals(); });

  const facts = (target: Element) => ({ target, via: "key" as const, at: { x: 0, y: 0 }, selection: "" });
  const textarea = (owned: boolean): Element =>
    Object.assign(new FakeField(), { closest: () => (owned ? {} : null), hasAttribute: () => false }) as unknown as Element;

  it("is no text field to the shell, so the terminal's own menu answers (key and mouse)", () => {
    expect(menuAt(textarea(true), facts(textarea(true)))).toBeNull();
  });
  it("is still a text field outside a widget that owns its fields", () => {
    expect(menuAt(textarea(false), facts(textarea(false)))).not.toBeNull();
  });
  it("the terminal's host declares that it owns them", () => {
    const host = { dataset: {} as DOMStringMap, addEventListener: () => undefined, removeEventListener: () => undefined };
    createTerminalMenu({ mouseReporting: () => false, facts: () => ({ selection: false, canPaste: true }), ops: ops() }).bind(host as unknown as HTMLElement);
    expect(host.dataset.menuOwnsFields).toBe("");
  });
});

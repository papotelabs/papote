// @vitest-environment jsdom
// A key pressed with the focus on nothing (keys/lastScope.ts, through KeymapHost): a view that
// redraws replaces the focused element and the focus falls to `body`; a character key then runs
// the command of the scope the person was last in while it is still drawn, else of the main tab's
// view. Never a key that is no character (Files' Delete), never behind a modal dialog, and the last
// scope is forgotten once the person focuses elsewhere or goes to another tab.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { KeyCommandDef } from "../src/keys/keymap";

const ran = vi.hoisted(() => [] as string[]);
vi.mock("../src/state/hostCommands", () => {
  const def = (owner: string, id: string, scope: string, key: string): KeyCommandDef => ({ owner, ownerName: owner, id, title: id, scope, defaults: [key], locked: false, palette: true });
  const list = [def("git", "review-skip", "git.review", "N"), def("files", "delete", "files.tree", "Delete"), def("other", "list-key", "list", "J")]
    .map((d) => ({ def: d, plugin: { id: d.owner } as never, run: () => { ran.push(`${d.owner}.${d.id}`); } }));
  return { hostCommands: () => list };
});

import { KeymapHost } from "../src/ui/keys/KeymapHost";
import { forgetScope } from "../src/keys/lastScope";
import { forgetGesture, viewMayFocus } from "../src/ui/lib/focusGate";

let dispose: (() => void) | undefined;
beforeAll(() => {
  // The palette scrolls its chosen row into view; jsdom lays nothing out.
  if (typeof Element.prototype.scrollIntoView !== "function") {
    Element.prototype.scrollIntoView = function scrollIntoView(this: Element) { /* nothing to scroll */ };
  }
  // An element connected and not hidden has a box.
  Element.prototype.getClientRects = function getClientRects(this: Element) {
    return (this.isConnected && this.closest("[hidden]") === null ? [new DOMRect(0, 0, 10, 10)] : []) as unknown as DOMRectList;
  };
});
beforeEach(() => {
  window.history.replaceState(null, "", "/w/ws/git/a.ts");
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(KeymapHost, { workspace: null }), host);
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  ran.length = 0;
  forgetScope();
  forgetGesture();
});

const press = (target: EventTarget, key: string, code: string) => {
  const e = new KeyboardEvent("keydown", { key, code, bubbles: true, cancelable: true });
  target.dispatchEvent(e);
  return e;
};

/** A view's scope with a button in it, as a plugin view draws it (`data-key-scope`). */
function scope(name: string, parent: HTMLElement = document.body): { box: HTMLElement; button: HTMLButtonElement } {
  const box = document.createElement("div");
  box.dataset.keyScope = name;
  const button = document.createElement("button");
  button.textContent = "Skip";
  box.append(button);
  parent.append(box);
  return { box, button };
}

/** The view redraws: its nodes are new, the focused one is gone. */
function redraw(box: HTMLElement): HTMLButtonElement {
  const fresh = document.createElement("button");
  box.replaceChildren(fresh);
  return fresh;
}

describe("a character key with the focus on nothing", () => {
  it("runs the command of the scope the person was last in, after the focused element was replaced", () => {
    const { box, button } = scope("git.review");
    button.focus();
    redraw(box);
    expect(document.activeElement).toBe(document.body);
    expect(press(document.body, "n", "KeyN").defaultPrevented).toBe(true);
    expect(ran).toEqual(["git.review-skip"]);
  });

  it("runs the main tab's view's command when nothing was focused since the page loaded", () => {
    const main = document.createElement("main");
    main.id = "work-area";
    document.body.append(main);
    scope("list", main);
    scope("git.review", main);
    press(document.body, "n", "KeyN");
    expect(ran).toEqual(["git.review-skip"]);
  });

  it("falls back to none once the person focused outside the scope, or its element is gone or hidden", () => {
    const { box, button } = scope("git.review");
    const outside = document.createElement("button");
    document.body.append(outside);
    button.focus();
    outside.focus();
    outside.remove();
    press(document.body, "n", "KeyN");
    expect(ran).toEqual([]);
    button.focus();
    box.hidden = true;
    redraw(box);
    press(document.body, "n", "KeyN");
    expect(ran).toEqual([]);
  });

  it("forgets the last scope on another tab", () => {
    const { box, button } = scope("git.review");
    button.focus();
    redraw(box);
    window.history.replaceState(null, "", "/w/ws/git/b.ts");
    press(document.body, "n", "KeyN");
    expect(ran).toEqual(["git.review-skip"]);
    window.history.replaceState(null, "", "/w/ws/files");
    press(document.body, "n", "KeyN");
    expect(ran).toEqual(["git.review-skip"]);
  });

  it("does nothing behind a modal dialog", () => {
    const { box, button } = scope("git.review");
    button.focus();
    redraw(box);
    const dialog = document.createElement("dialog");
    dialog.setAttribute("open", "");
    document.body.append(dialog);
    press(document.body, "n", "KeyN");
    expect(ran).toEqual([]);
  });
});

describe("a key a script dispatched", () => {
  it("runs the command but lends the plugin's views no focus move (only the person's trusted key does)", () => {
    const tab = document.createElement("main");
    tab.dataset.slot = "shell.tab";
    tab.innerHTML = '<div data-plugin="git" data-view="v"><section id="pane-root"><input id="filter"></section></div>';
    document.body.append(tab);
    const { button } = scope("git.review");
    button.focus();
    press(button, "n", "KeyN");
    expect(ran).toEqual(["git.review-skip"]);
    const root = document.getElementById("pane-root") as HTMLElement;
    expect(viewMayFocus(document.getElementById("filter") as HTMLElement, root)).toBe(false);
  });
});

describe("a key that is no character, or a scope that needs the focus", () => {
  it("never runs with the focus on nothing: Files' Delete deletes no file", () => {
    const { box, button } = scope("files.tree");
    button.focus();
    expect(press(button, "Delete", "Delete").defaultPrevented).toBe(true);
    expect(ran).toEqual(["files.delete"]);
    redraw(box);
    expect(press(document.body, "Delete", "Delete").defaultPrevented).toBe(false);
    expect(ran).toEqual(["files.delete"]);
  });

  it("is not fallen back to in list, editor or palette", () => {
    const { box, button } = scope("list");
    button.focus();
    redraw(box);
    press(document.body, "j", "KeyJ");
    expect(ran).toEqual([]);
  });
});

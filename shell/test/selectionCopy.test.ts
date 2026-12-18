// @vitest-environment jsdom
// The selection's Copy on every right-click menu: wherever the click is (not only on the selected
// text), not for a selection in a field or under `data-no-selection-copy`, and first in a menu a
// component draws itself (ui/lib/menuResolve.ts, Menu.tsx).

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { SEPARATOR, type MenuEntry } from "../src/ui/lib/contextMenu";
import { Menu, MenuItem } from "../src/ui/lib/Menu";
import { resolveMenu, selectedText } from "../src/ui/lib/menuResolve";

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  window.getSelection()?.removeAllRanges();
});

const ids = (entries: readonly MenuEntry[]) => entries.map((e) => (e === SEPARATOR ? "|" : e.id));

/** Puts `html` on the page and selects the contents of `#sel`. */
function page(html: string): void {
  document.body.innerHTML = html;
  const range = document.createRange();
  range.selectNodeContents(document.getElementById("sel") as Element);
  const sel = window.getSelection();
  sel?.removeAllRanges();
  sel?.addRange(range);
}

describe("the selection's Copy", () => {
  it("is offered for a right-click outside the selected text", () => {
    page(`<div id="parent"><p id="sel">selected words</p><p id="other">elsewhere</p></div>`);
    const other = document.getElementById("other") as Element;
    expect(selectedText()).toBe("selected words");
    expect(ids(resolveMenu(other, "mouse", { x: 0, y: 0 }))).toEqual(["text.copy"]);
    expect(ids(resolveMenu(document.getElementById("parent") as Element, "mouse", { x: 0, y: 0 }))).toEqual(["text.copy"]);
  });

  it("is not offered for a selection under data-no-selection-copy", () => {
    page(`<div data-no-selection-copy><p id="sel">a secret</p></div><p id="other">elsewhere</p>`);
    expect(selectedText()).toBe("");
    expect(resolveMenu(document.getElementById("other") as Element, "mouse", { x: 0, y: 0 })).toEqual([]);
  });

  it("is not added for a selection inside a text field", () => {
    document.body.innerHTML = `<input id="f" value="typed text"><p id="other">elsewhere</p>`;
    const input = document.getElementById("f") as HTMLInputElement;
    input.focus();
    input.setSelectionRange(0, 5);
    // The field's own menu answers for the field; nothing is added for a click elsewhere.
    const inField = ids(resolveMenu(input, "mouse", { x: 0, y: 0 }));
    expect(inField).toContain("edit.copy");
    expect(inField).not.toContain("text.copy");
    expect(resolveMenu(document.getElementById("other") as Element, "mouse", { x: 0, y: 0 })).toEqual([]);
  });

  it("is not offered for a selection that starts in a field", () => {
    document.body.innerHTML = `<div id="sel"><textarea id="t">abc</textarea> after</div>`;
    const range = document.createRange();
    range.setStart(document.getElementById("t") as Element, 0);
    range.setEnd(document.getElementById("sel")?.lastChild as Node, 3);
    window.getSelection()?.addRange(range);
    expect(selectedText()).toBe("");
  });
});

describe("a menu a component draws itself", () => {
  const draw = (at: { x: number; y: number } | null, selectionCopy?: boolean) => {
    dispose = render(
      () => createComponent(Menu, {
        open: true,
        at,
        label: "own",
        onClose: () => undefined,
        ...(selectionCopy === undefined ? {} : { selectionCopy }),
        get children() { return createComponent(MenuItem, { label: "Open", "data-menu-item": "open" }); },
      }),
      document.body,
    );
    return [...document.querySelectorAll("[role=menu] > *")].map((n) => n.getAttribute("data-menu-item") ?? n.tagName.toLowerCase());
  };

  it("starts with Copy for the selection, then a line", () => {
    page(`<p id="sel">selected words</p>`);
    expect(draw({ x: 1, y: 1 })).toEqual(["text.copy", "hr", "open"]);
  });

  it("is left as it was without a selection, or opened from an anchor", () => {
    document.body.innerHTML = "<p>none</p>";
    expect(draw({ x: 1, y: 1 })).toEqual(["open"]);
  });

  it("leaves the host's menu alone, which adds the group itself", () => {
    page(`<p id="sel">selected words</p>`);
    expect(draw({ x: 1, y: 1 }, false)).toEqual(["open"]);
  });

  it("adds nothing to a menu with no point", () => {
    page(`<p id="sel">selected words</p>`);
    expect(draw(null)).toEqual(["open"]);
  });
});

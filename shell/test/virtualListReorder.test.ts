// @vitest-environment jsdom
// A virtual list's rows that move (ui/lib/VirtualList.tsx, listReorder.ts): each row has a grip and
// the list says its keys; Alt+↓ asks the caller to move the focused row and moves nothing itself;
// once the caller holds the row at its new index, the focus follows it and the move is said. A
// tree's rows never move.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { RowRef } from "@papote/plugin";
import { VirtualList } from "../src/ui/lib/VirtualList";

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function mount(tree = false) {
  const [order, setOrder] = createSignal(["a", "b", "c", "d"]);
  const moves: { row: RowRef; to: number }[] = [];
  const focused: string[] = [];
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(VirtualList, {
    label: "Steps", tree, count: 4, density: "regular", multiselect: false, typeahead: false,
    selected: [], focusKey: undefined, scrollTo: undefined, domId: "v",
    row: (index) => {
      const key = order()[index];
      return key === undefined ? undefined : { key, label: `Step ${key}`, depth: 0, expanded: null, dim: false, icon: undefined };
    },
    indexOfKey: (key) => { const i = order().indexOf(key); return i < 0 ? undefined : i; },
    held: () => [0, 1, 2, 3],
    onRange: () => undefined,
    onSelect: () => undefined,
    onFocusKey: (key) => { focused.push(key); },
    onActivate: () => undefined,
    onToggle: () => undefined,
    onMenu: () => undefined,
    onTypeaheadMiss: () => undefined,
    onReorder: (row, to) => { moves.push({ row, to }); },
  }), host);
  const list = host.querySelector<HTMLElement>(tree ? "[role=tree]" : "[role=listbox]");
  if (!list) throw new Error("no list");
  return { host, list, setOrder, moves, focused };
}

const key = (el: Element, k: string, alt = false) => {
  el.dispatchEvent(new KeyboardEvent("keydown", { key: k, altKey: alt, bubbles: true, cancelable: true }));
};

describe("a reorderable virtual list", () => {
  it("draws a grip on each row and names its keys and how to move", () => {
    const { host, list } = mount();
    expect(host.querySelectorAll("[role=option] [data-row-grip]")).toHaveLength(4);
    expect(list.getAttribute("aria-keyshortcuts")).toBe("Alt+ArrowUp Alt+ArrowDown");
    const hint = document.getElementById(list.getAttribute("aria-describedby") ?? "");
    expect(hint?.textContent).toContain("Alt+Up");
  });

  it("asks to move the focused row with Alt+↓, moves nothing itself, and follows it once the view moved it", () => {
    const { host, list, setOrder, moves, focused } = mount();
    list.focus();
    key(list, "Home");
    key(list, "ArrowDown", true);
    expect(moves).toEqual([{ row: { key: "a", index: 0 }, to: 1 }]);
    // The view has not moved it: row 0 is still "a", and nothing was said.
    expect(host.querySelector('[data-index="0"]')?.getAttribute("data-key")).toBe("a");
    expect(host.querySelector("[role=status]")?.textContent).toBe("");
    setOrder(["b", "a", "c", "d"]);
    expect(focused.at(-1)).toBe("a");
    expect(list.getAttribute("aria-activedescendant")).toBe("v-row-1");
    expect(host.querySelector("[role=status]")?.textContent).toBe("Moved to position 2 of 4");
  });

  it("takes Alt+↑ on the first row without asking anything", () => {
    const { list, moves } = mount();
    list.focus();
    key(list, "Home");
    key(list, "ArrowUp", true);
    expect(moves).toEqual([]);
  });
});

describe("a virtual tree", () => {
  it("never moves its rows", () => {
    const { host, list, moves } = mount(true);
    list.focus();
    key(list, "Home");
    key(list, "ArrowDown", true);
    expect(moves).toEqual([]);
    expect(host.querySelector("[data-row-grip]")).toBeNull();
    expect(list.hasAttribute("aria-keyshortcuts")).toBe(false);
  });
});

// @vitest-environment jsdom
// The virtual list, drawn (ui/lib/VirtualList.tsx): a key that moves to a row not held yet waits
// for it, but a later choice of a held row drops that wait, so the old row arriving (a scroll back)
// does not take the selection and the focus; and what the caller's callbacks read is not followed
// by the list's effects.

import { createComponent, createSignal, type ComponentProps } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { contextMenu } from "../src/ui/lib/contextMenu";
import { VirtualList, type RowInfo } from "../src/ui/lib/VirtualList";

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const COUNT = 10;
const info = (index: number): RowInfo => ({ key: `k${String(index)}`, label: `row ${String(index)}`, depth: 0, expanded: null, dim: false, icon: undefined });

function mount(onRange: (from: number, to: number) => void = () => undefined, extra: Partial<ComponentProps<typeof VirtualList>> = {}) {
  const [held, setHeld] = createSignal<readonly number[]>([0, 1, 2]);
  const selected: string[][] = [];
  const focused: string[] = [];
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(VirtualList, {
    label: "Rows", tree: false, count: COUNT, density: "regular", multiselect: false, typeahead: false,
    selected: [], focusKey: undefined, scrollTo: undefined, domId: "v",
    row: (index) => (held().includes(index) ? info(index) : undefined),
    indexOfKey: (key) => {
      const index = Number(key.slice(1));
      return held().includes(index) ? index : undefined;
    },
    held,
    onRange,
    onSelect: (keys) => { selected.push(keys); },
    onFocusKey: (key) => { focused.push(key); },
    onActivate: () => undefined,
    onToggle: () => undefined,
    onMenu: () => undefined,
    onTypeaheadMiss: () => undefined,
    ...extra,
  }), host);
  const list = host.querySelector<HTMLElement>("[role=listbox]");
  if (!list) throw new Error("no list");
  return { host, list, setHeld, selected, focused };
}

const key = (el: Element, k: string) => {
  el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }));
};

describe("a selection waiting for a row", () => {
  it("is dropped when a held row is chosen before it comes", () => {
    const { list, setHeld, selected, focused } = mount();
    list.focus();
    key(list, "End");
    // Row 9 is not held: nothing is selected yet.
    expect(selected).toEqual([]);
    key(list, "Home");
    expect(selected).toEqual([["k0"]]);
    // Row 9 comes later (the person scrolled back to it): it takes neither selection nor focus.
    setHeld([0, 1, 2, 9]);
    expect(selected).toEqual([["k0"]]);
    expect(focused.at(-1)).toBe("k0");
    expect(focused).not.toContain("k9");
  });

  it("is dropped by a click on a held row", () => {
    const { host, list, setHeld, selected } = mount();
    const row = host.querySelector<HTMLElement>('[data-index="1"]');
    if (!row) throw new Error("no row 1");
    list.focus();
    // Down to row 1, then (rows 2 and 3 dropped by the caller) down twice: row 3 is waited for.
    key(list, "ArrowDown");
    setHeld([0, 1]);
    key(list, "ArrowDown");
    key(list, "ArrowDown");
    row.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
    expect(selected.at(-1)).toEqual(["k1"]);
    setHeld([0, 1, 2, 3]);
    expect(selected.at(-1)).toEqual(["k1"]);
  });

  it("is taken when its row comes and nothing was chosen since", () => {
    const { list, setHeld, selected, focused } = mount();
    list.focus();
    key(list, "End");
    setHeld([0, 1, 2, 9]);
    expect(selected).toEqual([["k9"]]);
    expect(focused.at(-1)).toBe("k9");
  });
});

describe("its rows", () => {
  it("are placed in the list's content box, so a padding of the list (SCROLL_AT_EDGE) insets them", () => {
    const { host, list } = mount();
    const sizer = host.querySelector<HTMLElement>('[data-index="0"]')?.parentElement;
    expect(sizer?.parentElement).toBe(list);
    expect(sizer?.classList.contains("relative")).toBe(true);
  });
});

describe("a right-click", () => {
  const rightClick = (el: Element | null) => {
    const e = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
    el?.dispatchEvent(e);
    return e;
  };

  it("in a row's element that declares its own menu is left to that menu, by the row and by the list", () => {
    const menus: (string | null)[] = [];
    const { host, list } = mount(undefined, {
      content: (index) => {
        const own = document.createElement("span");
        own.dataset.own = String(index);
        contextMenu(own, () => []);
        return own;
      },
      onMenu: (row) => { menus.push(row?.key ?? null); },
    });
    expect(rightClick(host.querySelector('[data-own="1"]')).defaultPrevented).toBe(false);
    expect(menus).toEqual([]);
    // The row elsewhere, and the list off the rows, still open theirs.
    expect(rightClick(host.querySelector('[data-index="1"]')).defaultPrevented).toBe(true);
    expect(rightClick(list).defaultPrevented).toBe(true);
    expect(menus).toEqual(["k1", null]);
  });
});

describe("the caller's callbacks", () => {
  it("are not followed: a signal onRange reads does not ask for the range again", () => {
    const [mood, setMood] = createSignal(0);
    const asked: number[] = [];
    mount(() => { asked.push(mood()); });
    expect(asked).toHaveLength(1);
    setMood(1);
    setMood(2);
    expect(asked).toHaveLength(1);
  });
});

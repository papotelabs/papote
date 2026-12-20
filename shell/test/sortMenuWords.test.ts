// @vitest-environment jsdom
// The sort menu's words for "no sort" (ui/lib/SelectListBar.tsx, SelectList.tsx): the person's
// "manual order" when they can move the rows (`onReorder`), else the caller's "default order"
// (a plugin's `ui-item-list` with `sortOptions` and no `reorderable`). `manualOrder` says it
// outright, for a list that takes `onReorder` away while it is filtered (the conversation list).

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { SelectList } from "../src/ui/lib/SelectList";

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  Object.defineProperty(Element.prototype, "scrollIntoView", { configurable: true, value: () => undefined });
});

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const need = <T extends Element>(found: T | null, what: string): T => {
  if (!found) throw new Error(`no ${what}`);
  return found;
};

function draw(o: { reorder: boolean; manualOrder?: boolean }) {
  const [reorder, setReorder] = createSignal(o.reorder);
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(SelectList<string>, {
    label: "Items",
    items: ["b", "a"],
    itemKey: (item) => item,
    children: (item) => item,
    sortOptions: [{ id: "name", label: "Name", compare: (x: string, y: string) => x.localeCompare(y) }],
    get onReorder() { return reorder() ? () => undefined : undefined; },
    ...(o.manualOrder === undefined ? {} : { manualOrder: o.manualOrder }),
  }), host);
  const button = need(host.querySelector<HTMLButtonElement>("button[data-sort]"), "sort button");
  button.click();
  /** The button's name, and the menu's first item: its label, that it is the "no sort" one, checked. */
  const words = () => {
    const items = [...document.querySelectorAll<HTMLElement>("[role=menu] [role=menuitemcheckbox]")];
    const first = need(items[0] ?? null, "the first item");
    const label = need(first.querySelector(":scope > span:not(.ui-menu-check)"), "its label");
    return { button: button.getAttribute("aria-label"), first: label.textContent, own: first.hasAttribute("data-sort-none"), checked: first.getAttribute("aria-checked") };
  };
  return { words, setReorder };
}

const MANUAL = { button: "Sort: manual order", first: "Manual order", own: true, checked: "true" };
const DEFAULT = { button: "Sort: default order", first: "Default order", own: true, checked: "true" };

describe("the sort menu's words for no sort", () => {
  it("are the manual order for a list whose rows the person moves", () => {
    expect(draw({ reorder: true }).words()).toEqual(MANUAL);
  });

  it("are the default order for a list that cannot be reordered", () => {
    expect(draw({ reorder: false }).words()).toEqual(DEFAULT);
  });

  it("follow onReorder as it comes and goes, when the caller says nothing more", () => {
    const list = draw({ reorder: true });
    list.setReorder(false);
    expect(list.words()).toEqual(DEFAULT);
    list.setReorder(true);
    expect(list.words()).toEqual(MANUAL);
  });

  it("stay the manual order with manualOrder, while onReorder is away (a filtered list)", () => {
    const list = draw({ reorder: true, manualOrder: true });
    expect(list.words()).toEqual(MANUAL);
    list.setReorder(false);
    expect(list.words()).toEqual(MANUAL);
  });

  it("are the default order with manualOrder false, even with onReorder", () => {
    expect(draw({ reorder: true, manualOrder: false }).words()).toEqual(DEFAULT);
  });
});

// @vitest-environment jsdom
// SelectList's focus after a move (ui/lib/SelectList.tsx): the moved row keeps the focus when the
// caller applies the move; when the caller ignores it, a later, unrelated change of the items (a
// new conversation) does not pull the focus back to that row.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { applyMove, type ReorderTarget } from "../src/ui/lib/listOrder";
import { SelectList } from "../src/ui/lib/SelectList";

let dispose: (() => void) | undefined;
beforeAll(() => {
  // jsdom lays nothing out and has no scrollIntoView.
  Object.defineProperty(Element.prototype, "scrollIntoView", { configurable: true, value: () => undefined });
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function mount(apply: boolean) {
  const [items, setItems] = createSignal(["a", "b", "c"]);
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(SelectList<string>, {
    label: "Items",
    get items() { return items(); },
    itemKey: (item) => item,
    children: (item) => item,
    onReorder: (keys: string[], to: ReorderTarget) => {
      if (apply) setItems(applyMove([items()], keys, to).flat());
    },
  }), host);
  const row = (key: string) => {
    const el = host.querySelector<HTMLElement>(`[role=option][data-key="${key}"]`);
    if (!el) throw new Error(`no row ${key}`);
    return el;
  };
  return { row, items, setItems };
}

const key = (el: Element, k: string, alt = false) => {
  el.dispatchEvent(new KeyboardEvent("keydown", { key: k, altKey: alt, bubbles: true, cancelable: true }));
};
const settle = () => new Promise((r) => setTimeout(r, 0));

describe("the focus after a move", () => {
  it("stays on the moved row when the caller applies the move", async () => {
    const { row, items } = mount(true);
    row("a").focus();
    key(row("a"), "ArrowDown", true);
    await settle();
    expect(items()).toEqual(["b", "a", "c"]);
    expect(document.activeElement).toBe(row("a"));
  });

  it("is not pulled back to a move the caller ignored by a later change", async () => {
    const { row, setItems } = mount(false);
    row("a").focus();
    key(row("a"), "ArrowDown", true);
    await settle();
    // The person goes on to another row, then a new item comes in.
    key(row("a"), "ArrowDown");
    expect(document.activeElement).toBe(row("b"));
    setItems(["new", "a", "b", "c"]);
    await settle();
    expect(document.activeElement).toBe(row("b"));
  });
});

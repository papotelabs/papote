// @vitest-environment jsdom
// SelectList with `arrange` (rows rearranged or left out after the sort, as the conversation tree
// does), `movable` (only top-level rows move) and `onExpand` (ArrowRight / ArrowLeft).

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import type { ReorderTarget } from "../src/ui/lib/listOrder";
import { SelectList } from "../src/ui/lib/SelectList";

let dispose: (() => void) | undefined;
beforeAll(() => {
  Object.defineProperty(Element.prototype, "scrollIntoView", { configurable: true, value: () => undefined });
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const isChild = (item: string) => item.includes(".");
const parentOf = (item: string) => item.split(".")[0] ?? item;

function mount() {
  const [items, setItems] = createSignal(["p", "p.1", "p.2", "q"]);
  const [folded, setFolded] = createSignal(false);
  const [selected, setSelected] = createSignal<string[]>([]);
  const moves: { keys: string[]; to: ReorderTarget }[] = [];
  const expands: string[] = [];
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(SelectList<string>, {
    label: "Items",
    get items() { return items(); },
    itemKey: (item) => item,
    children: (item) => item,
    arrange: (rows: readonly string[]) => (folded() ? rows.filter((r) => !isChild(r)) : rows),
    movable: (item: string) => !isChild(item),
    onExpand: (item: string, action: "expand" | "collapse") => {
      expands.push(`${action}:${item}`);
      if (action === "collapse" && isChild(item)) return parentOf(item);
      if (action === "collapse") { setFolded(true); return item; }
      if (item === "p" && folded()) { setFolded(false); return item; }
      return undefined;
    },
    get selected() { return selected(); },
    onSelectionChange: (next: string[]) => { setSelected(next); },
    onReorder: (keys: string[], to: ReorderTarget) => { moves.push({ keys, to }); },
  }), host);
  const keysShown = () => [...host.querySelectorAll<HTMLElement>("[role=option]")].map((el) => el.dataset.key);
  const row = (key: string) => {
    const el = host.querySelector<HTMLElement>(`[role=option][data-key="${key}"]`);
    if (!el) throw new Error(`no row ${key}`);
    return el;
  };
  return { row, keysShown, setItems, setFolded, selected, setSelected, moves, expands, host };
}

const press = (el: Element, k: string, init: KeyboardEventInit = {}) => {
  el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, ...init }));
};
const settle = () => new Promise((r) => setTimeout(r, 0));

describe("SelectList arrange", () => {
  it("draws the arranged rows and selects among them only", () => {
    const { row, keysShown, setFolded, selected } = mount();
    expect(keysShown()).toEqual(["p", "p.1", "p.2", "q"]);
    setFolded(true);
    expect(keysShown()).toEqual(["p", "q"]);
    row("p").focus();
    press(row("p"), "a", { ctrlKey: true });
    expect(selected()).toEqual(["p", "q"]);
  });

  it("walks the arranged rows with the arrow keys", () => {
    const { row, setFolded } = mount();
    setFolded(true);
    row("p").focus();
    press(row("p"), "ArrowDown");
    expect(document.activeElement).toBe(row("q"));
  });

  it("moves a top-level row over the top-level rows, the nested ones left out of the move", async () => {
    const { row, moves, setItems } = mount();
    row("p").focus();
    press(row("p"), "ArrowDown", { altKey: true });
    expect(moves).toHaveLength(1);
    expect(moves[0]?.keys).toEqual(["p"]);
    expect(moves[0]?.to).toMatchObject({ group: 0, index: 1, before: null });
    setItems(["q", "p", "p.1", "p.2"]);
    await settle();
    expect(document.activeElement).toBe(row("p"));
  });

  it("does not move a nested row on its own", () => {
    const { row, moves } = mount();
    row("p.1").focus();
    press(row("p.1"), "ArrowDown", { altKey: true });
    expect(moves).toEqual([]);
  });

  it("moves the selected top-level rows and leaves the nested ones in the selection out", () => {
    const { row, moves, setSelected } = mount();
    setSelected(["p", "p.1"]);
    row("p").focus();
    press(row("p"), "ArrowDown", { altKey: true });
    expect(moves[0]?.keys).toEqual(["p"]);
  });
});

describe("SelectList onExpand", () => {
  it("passes ArrowLeft and ArrowRight to the caller and follows the key it answers", async () => {
    const { row, keysShown, expands } = mount();
    row("p.1").focus();
    press(row("p.1"), "ArrowLeft");
    expect(document.activeElement).toBe(row("p"));
    press(row("p"), "ArrowLeft");
    await settle();
    expect(keysShown()).toEqual(["p", "q"]);
    press(row("p"), "ArrowRight");
    await settle();
    expect(keysShown()).toEqual(["p", "p.1", "p.2", "q"]);
    expect(expands).toEqual(["collapse:p.1", "collapse:p", "expand:p"]);
  });

  it("lets the key through when the caller has no use for it", () => {
    const { row, expands } = mount();
    row("q").focus();
    press(row("q"), "ArrowRight");
    expect(expands).toEqual(["expand:q"]);
    expect(document.activeElement).toBe(row("q"));
  });
});

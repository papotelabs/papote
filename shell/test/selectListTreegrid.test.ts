// @vitest-environment jsdom
// SelectList with `treegrid` (rows that hold controls, as the conversation list's): a treegrid of
// rows of one cell, each group a rowgroup named by its header row, the keys as a listbox's; and
// without it the listbox it always was.

import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { SelectList } from "../src/ui/lib/SelectList";

let dispose: (() => void) | undefined;
beforeAll(() => {
  Object.defineProperty(Element.prototype, "scrollIntoView", { configurable: true, value: () => undefined });
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const GROUPS = { One: ["a", "b"], Two: ["c"] } as const;
type Group = keyof typeof GROUPS;

function mount(treegrid: boolean): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(SelectList<string, Group>, {
    label: "Items",
    groups: ["One", "Two"],
    groupItems: (g: Group) => GROUPS[g],
    groupLabel: (g: Group) => g,
    itemKey: (item) => item,
    children: (item): JSX.Element => {
      const b = document.createElement("button");
      b.type = "button";
      b.textContent = item;
      return b;
    },
    ...(treegrid ? { treegrid: { level: () => 1, expanded: (item: string) => (item === "a" ? true : undefined) } } : {}),
  }), host);
  return host;
}

const press = (el: Element, key: string) => { el.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true })); };

describe("SelectList as a treegrid", () => {
  it("draws rows of one cell in rowgroups named by their header row", () => {
    const host = mount(true);
    const grid = host.querySelector<HTMLElement>("[role=treegrid]");
    expect(grid?.getAttribute("aria-label")).toBe("Items");
    expect(host.querySelector("[role=listbox], [role=option], [role=group]")).toBeNull();
    const groups = [...host.querySelectorAll<HTMLElement>("[role=rowgroup]")];
    expect(groups).toHaveLength(2);
    const names = groups.map((g) => document.getElementById(g.getAttribute("aria-labelledby") ?? "")?.textContent);
    expect(names).toEqual(["One", "Two"]);
    const header = groups[0]?.querySelector("[role=rowheader]");
    expect(header?.parentElement?.getAttribute("role")).toBe("row");
    const rows = [...host.querySelectorAll<HTMLElement>("[role=row][data-key]")];
    expect(rows.map((r) => r.dataset.key)).toEqual(["a", "b", "c"]);
    expect(rows.map((r) => r.getAttribute("aria-level"))).toEqual(["1", "1", "1"]);
    expect(rows.map((r) => r.getAttribute("aria-expanded"))).toEqual(["true", null, null]);
    expect(rows.map((r) => r.getAttribute("aria-selected"))).toEqual(["false", "false", "false"]);
    for (const r of rows) expect(r.querySelectorAll(":scope > [role=gridcell] > button")).toHaveLength(1);
  });

  it("moves the focus and the selection over the rows, never the header rows", () => {
    const host = mount(true);
    const row = (key: string) => host.querySelector<HTMLElement>(`[role=row][data-key="${key}"]`) as HTMLElement;
    row("a").focus();
    press(row("a"), "ArrowDown");
    press(row("b"), "ArrowDown");
    expect(document.activeElement).toBe(row("c"));
    expect(row("c").tabIndex).toBe(0);
    press(row("c"), " ");
    expect(row("c").getAttribute("aria-selected")).toBe("true");
  });

  it("stays a listbox of options in groups without it", () => {
    const host = mount(false);
    expect(host.querySelector("[role=listbox]")).not.toBeNull();
    expect(host.querySelectorAll("[role=group]")).toHaveLength(2);
    expect(host.querySelectorAll("[role=option]")).toHaveLength(3);
    expect(host.querySelector("[role=treegrid], [role=row], [role=gridcell], [aria-level]")).toBeNull();
  });
});

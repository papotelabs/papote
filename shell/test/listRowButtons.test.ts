// @vitest-environment jsdom
// A `ui-list-item`'s trailing `ui-icon-button`s (wiki: Remote rendering, "Virtual lists"): at most
// two per row; only the focused row's are tab stops, so the list stays one stop and Tab reaches
// that row's buttons; a press sends `press` and never selects or activates the row; a mouse press
// leaves the focus where it was.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { ROOT_ID } from "../src/plugins/protocol";
import { ViewTree, type ElementNode } from "../src/plugins/tree";
import { VirtualList, type RowInfo } from "../src/ui/lib/VirtualList";
import { IconButton } from "../src/ui/plugins/RemoteControls";
import type { Ctx } from "../src/ui/plugins/remoteCtx";

const button = (id: string, icon: string, label: string) => ({ id, kind: "element", tag: "ui-icon-button", props: { icon, label }, events: ["press"], children: [] });
const item = (id: string, index: number, children: unknown[]) => ({
  id, kind: "element", tag: "ui-list-item", props: { index, key: `k${String(index)}`, label: `row ${String(index)}` }, events: [], children,
});
const list = (children: unknown[]) => ({
  op: "insert", parent: ROOT_ID, index: 0,
  node: { id: "L", kind: "element", tag: "ui-list", props: { count: 2, label: "Scripts" }, events: ["select", "activate"], children },
});

describe("the contract: icon buttons in a row", () => {
  it("takes one or two, and refuses a third, whole or inserted later", () => {
    const tree = new ViewTree();
    expect(tree.apply([list([item("r0", 0, [button("b0", "play", "Start dev"), button("b1", "x", "Remove dev")])])])).toEqual([]);
    expect(tree.apply([{ op: "insert", parent: "r0", index: 2, node: button("b2", "x", "More") }]))
      .toEqual([{ code: "bad-node", node: "b2", message: "ui-list-item holds at most 2 ui-icon-button." }]);
    const whole = new ViewTree();
    const refused = whole.apply([list([item("r0", 0, [button("c0", "play", "a"), button("c1", "play", "b"), button("c2", "play", "c")])])]);
    expect(refused.map((r) => r.code)).toEqual(["bad-node"]);
  });

  it("still refuses a plain button in a row", () => {
    const tree = new ViewTree();
    const refused = tree.apply([list([item("r0", 0, [{ id: "b", kind: "element", tag: "ui-button", props: {}, events: [], children: [] }])])]);
    expect(refused.map((r) => r.code)).toEqual(["bad-node"]);
  });
});

describe("a row's buttons, drawn", () => {
  beforeAll(() => {
    // jsdom has no ResizeObserver; the list only needs one to read its height.
    vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  });
  let dispose: (() => void) | undefined;
  afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

  function mount() {
    const tree = new ViewTree();
    expect(tree.apply([list([item("r0", 0, [button("b0", "play", "Start dev")]), item("r1", 1, [button("b1", "square", "Stop api")])])])).toEqual([]);
    const events: [string, string][] = [];
    const els = new Map<string, HTMLElement | undefined>();
    const ctx = {
      rt: { tree, event: (node: string, name: string) => { events.push([node, name]); } },
      setEl: (id: string, el: HTMLElement | undefined) => { els.set(id, el); },
      el: (id: string) => els.get(id),
    } as unknown as Ctx;
    const node = (id: string) => tree.nodes[id] as ElementNode;
    const selected: string[][] = [];
    const activated: string[] = [];
    const row = (index: number): RowInfo => ({ key: `k${String(index)}`, label: `row ${String(index)}`, depth: 0, expanded: null, dim: false, icon: undefined });
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(VirtualList, {
      label: "Scripts", tree: false, count: 2, density: "regular", multiselect: false, typeahead: false,
      selected: [], focusKey: undefined, scrollTo: undefined, domId: "t",
      row, indexOfKey: (key) => (key === "k0" ? 0 : key === "k1" ? 1 : undefined), held: () => [0, 1],
      content: (index) => createComponent(IconButton, { node: node(index === 0 ? "b0" : "b1"), ctx }),
      onRange: () => undefined,
      onSelect: (keys) => { selected.push(keys); },
      onFocusKey: () => undefined,
      onActivate: (r) => { activated.push(r.key); },
      onToggle: () => undefined,
      onMenu: () => undefined,
      onTypeaheadMiss: () => undefined,
    }), host);
    const listEl = host.querySelector<HTMLElement>("[role=listbox]");
    const buttons = [...host.querySelectorAll<HTMLButtonElement>("button[data-row-button]")];
    if (!listEl || buttons.length !== 2) throw new Error("the list and its two row buttons are not drawn");
    return { listEl, buttons, events, selected, activated };
  }

  it("are tab stops on the focused row only", () => {
    const { listEl, buttons } = mount();
    expect(buttons.map((b) => b.tabIndex)).toEqual([-1, -1]);
    listEl.focus();
    expect(buttons.map((b) => b.tabIndex)).toEqual([0, -1]);
    listEl.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
    expect(buttons.map((b) => b.tabIndex)).toEqual([-1, 0]);
  });

  it("send press, and never select nor activate the row", () => {
    const { buttons, events, selected, activated } = mount();
    buttons[0]?.click();
    buttons[0]?.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    buttons[0]?.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    expect(events).toEqual([["b0", "press"]]);
    expect(selected).toEqual([]);
    expect(activated).toEqual([]);
  });

  it("leave the focus on the list when pressed with the mouse", () => {
    const { listEl, buttons } = mount();
    listEl.focus();
    const down = new MouseEvent("mousedown", { bubbles: true, cancelable: true });
    buttons[1]?.dispatchEvent(down);
    expect(down.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(listEl);
  });

  // QA at 400px: each + grew to the library's 44px touch floor in a 22px row, over the next row's.
  it("are never taller than their row, under regular width too", () => {
    const { buttons } = mount();
    const row = buttons[0]?.closest<HTMLElement>(".ui-virtual-row");
    const rules = (row?.className ?? "").split(/\s+/);
    expect(buttons[0]?.className).toContain("max-regular:min-block-[44px]");
    expect(rules).toEqual(expect.arrayContaining([
      "[&_.ui-icon-button]:block-[calc(var(--row-h)_-_2px)]",
      "[&_.ui-icon-button]:min-block-0",
      "[&_.ui-icon-button]:max-block-[calc(var(--row-h)_-_2px)]",
    ]));
  });

  it("give way before the row's name does, which keeps a readable floor", () => {
    mount();
    const name = document.querySelector<HTMLElement>("[data-row-part=name]");
    const trailing = document.querySelector<HTMLElement>("[data-row-part=trailing]");
    expect(name?.className).toContain("min-inline-[min(8ch,40%)]");
    expect(trailing?.classList.contains("flex-none")).toBe(false);
    expect(trailing?.className).toContain("shrink-[4]");
    // It stops shrinking at its buttons (long names pushed each + out of the row): its texts break
    // anywhere, so they count for next to nothing in that floor, and are clamped to one line.
    for (const rule of ["min-inline-min", "[&>.ui-text]:line-clamp-1", "[&>.ui-text]:break-all", "[&>.ui-text]:whitespace-normal"]) {
      expect(trailing?.classList.contains(rule)).toBe(true);
    }
  });

  it("are named and keep their own look in a row", () => {
    const { buttons } = mount();
    expect(buttons.map((b) => b.getAttribute("aria-label"))).toEqual(["Start dev", "Stop api"]);
    expect(buttons.every((b) => b.classList.contains("ui-icon-button"))).toBe(true);
  });
});

// @vitest-environment jsdom
// A `ui-splitter` with `narrow` (ui/lib/Splitter.tsx's SplitView): under 40rem of its own width
// its regions take turns as a tab's pane and its page do (QA: Files stacked its Explorer over its
// editor in a narrow tab, as the Git panes did). Only the region named shows, the other kept
// mounted and not drawn, the bar hidden; `narrow` is told at the first measure and at each crossing;
// the focus follows the region shown. Without the prop, nothing changes. jsdom lays nothing out:
// the box's width is given, and a ResizeObserver stand-in reports it.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { ViewTree } from "../src/plugins/tree";
import { SplitView } from "../src/ui/lib/Splitter";
import { listFocusTarget, turnsAt } from "../src/ui/lib/turnFocus";

let width = 500;
const observers: (() => void)[] = [];
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class {
    private readonly cb: () => void;
    constructor(cb: () => void) { this.cb = cb; }
    observe(): void { observers.push(this.cb); }
    disconnect(): void { /* none */ }
  });
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    const w = this.classList.contains("ui-splitter") ? width : 0;
    return { width: w, height: 0, x: 0, y: 0, top: 0, left: 0, right: w, bottom: 0, toJSON: () => ({}) };
  });
});
let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; observers.length = 0; width = 500; });

/** The box grew or shrank to `w` px. */
function resize(w: number): void {
  width = w;
  for (const cb of observers) cb();
}

function mount(narrow: () => "first" | "second" | undefined, onNarrow?: (n: boolean) => void): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(SplitView, {
    label: "Resize",
    share: { value: 30, min: 10, max: 90 },
    get narrow() { return narrow(); },
    onNarrow,
    get first() { const b = document.createElement("button"); b.textContent = "a.txt"; b.dataset.row = ""; return b; },
    get second() { const t = document.createElement("textarea"); return t; },
  }), host);
  return host;
}

const region = (host: HTMLElement, which: string) => host.querySelector<HTMLElement>(`[data-region="${which}"]`);

describe("a splitter without narrow", () => {
  it("acts as before: no container, no turns, nothing told", () => {
    const told = vi.fn();
    const host = mount(() => undefined, told);
    const box = host.querySelector<HTMLElement>(".ui-splitter");
    expect(box?.className).not.toContain("@container/split");
    expect(region(host, "first")?.hasAttribute("tabindex")).toBe(false);
    expect(region(host, "second")?.className).not.toContain("invisible");
    expect(host.querySelector('[role="separator"]')?.className).not.toContain("/split:hidden");
    expect(told).not.toHaveBeenCalled();
  });
});

describe("a splitter with narrow", () => {
  it("shows the region it names alone under 40rem, the other mounted and not drawn, the bar hidden", () => {
    const host = mount(() => "first");
    expect(host.querySelector(".ui-splitter")?.className).toContain("@container/split");
    expect(host.querySelector(".ui-splitter")?.getAttribute("data-narrow")).toBe("first");
    expect(region(host, "first")?.className).toContain("@max-[40rem]/split:flex-[1_1_0]!");
    expect(region(host, "second")?.className.split(/\s+/)).toEqual(expect.arrayContaining(["@max-[40rem]/split:invisible", "@max-[40rem]/split:absolute"]));
    expect(region(host, "second")?.querySelector("textarea")).not.toBeNull();
    expect(host.querySelector('[role="separator"]')?.className).toContain("@max-[40rem]/split:hidden");
  });

  it("tells the view at its first measure and each time its width crosses 40rem, never in between", () => {
    const told: boolean[] = [];
    mount(() => "first", (n) => { told.push(n); });
    expect(told).toEqual([true]);
    resize(600);
    expect(told).toEqual([true]);
    resize(700);
    expect(told).toEqual([true, false]);
    resize(900);
    resize(320);
    expect(told).toEqual([true, false, true]);
  });

  it("takes the focus to the region shown when narrow, and back to the control it left", async () => {
    const [narrow, setNarrow] = createSignal<"first" | "second">("first");
    const host = mount(narrow);
    const row = host.querySelector<HTMLElement>("[data-row]");
    row?.focus();
    setNarrow("second");
    await vi.waitFor(() => { expect(document.activeElement).toBe(region(host, "second")); });
    setNarrow("first");
    await vi.waitFor(() => { expect(document.activeElement).toBe(row); });
  });

  it("takes the focus to the region shown when the focused control went in the same update", async () => {
    const [narrow, setNarrow] = createSignal<"first" | "second">("second");
    const host = mount(narrow);
    const field = region(host, "second")?.querySelector("textarea");
    field?.focus();
    expect(document.activeElement).toBe(field);
    // The last file tab closed from the keyboard: its editor goes as the view turns to the list.
    field?.remove();
    expect(document.activeElement).toBe(document.body);
    setNarrow("first");
    await vi.waitFor(() => { expect(document.activeElement).toBe(host.querySelector("[data-row]")); });
  });

  it("makes no new observer and tells nothing again when only the region shown changes", () => {
    const told: boolean[] = [];
    const [narrow, setNarrow] = createSignal<"first" | "second">("first");
    mount(narrow, (n) => { told.push(n); });
    const watching = observers.length;
    setNarrow("second");
    setNarrow("first");
    expect(observers.length).toBe(watching);
    expect(told).toEqual([true]);
  });

  it("moves no focus while wide", async () => {
    const [narrow, setNarrow] = createSignal<"first" | "second">("first");
    const host = mount(narrow);
    resize(900);
    const row = host.querySelector<HTMLElement>("[data-row]");
    row?.focus();
    setNarrow("second");
    await Promise.resolve();
    await Promise.resolve();
    expect(document.activeElement).toBe(row);
  });
});

describe("the turns' rules", () => {
  it("take turns under 40rem of the root's font", () => {
    expect(turnsAt(639, 16)).toBe(true);
    expect(turnsAt(640, 16)).toBe(false);
    expect(turnsAt(0, 16)).toBe(false);
    expect(turnsAt(700, 20)).toBe(true);
  });

  it("bring the focus back to the row left, else the selected row, else the first control, else the list", () => {
    const list = document.createElement("div");
    const a = document.createElement("button");
    const b = document.createElement("div");
    b.setAttribute("aria-selected", "true");
    b.tabIndex = -1;
    list.append(a, b);
    document.body.append(list);
    expect(listFocusTarget(list, a)).toBe(a);
    expect(listFocusTarget(list, null)).toBe(b);
    b.remove();
    expect(listFocusTarget(list, document.createElement("button"))).toBe(a);
    a.remove();
    expect(listFocusTarget(list, null)).toBe(list);
    expect(listFocusTarget(null, null)).toBeNull();
  });

  it("are accepted by the tree: the prop and the event", () => {
    const tree = new ViewTree();
    const refused = tree.apply([{ op: "insert", parent: "~", index: 0, node: { id: "s", kind: "element", tag: "ui-splitter", props: { label: "Files", narrow: "second" }, events: ["narrow"], children: [] } }]);
    expect(refused).toEqual([]);
    expect(tree.listens("s", "narrow")).toBe(true);
  });
});

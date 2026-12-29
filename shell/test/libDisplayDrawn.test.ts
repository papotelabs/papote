// @vitest-environment jsdom
// The library's display parts, drawn (ui/lib/display.tsx): a threshold mark at 0 is drawn, and a
// table whose rows are selectable is a `grid` with one tab stop (the selected row, else the table,
// which hands the focus to its first row), where `aria-selected` on a row is read.

import { createComponent, createSignal, For } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Empty, Progress, Table, TableCell, TableRow } from "../src/ui/lib/display";

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function mount(draw: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => draw() as Element, host);
  return host;
}

describe("a plugin's empty state", () => {
  it("compact: the icon beside the words, with no room lifted around them", () => {
    const host = mount(() => createComponent(Empty, { title: "Not set up", text: "Add a key.", icon: "key", level: 3, compact: true }));
    const box = host.querySelector<HTMLElement>("[data-empty='plugin']");
    expect(box?.hasAttribute("data-compact")).toBe(true);
    expect(box?.className).not.toMatch(/pbe-|justify-center/);
    expect(box?.querySelector("h3")?.textContent).toBe("Not set up");
  });

  it("stacked and centred by default", () => {
    const host = mount(() => createComponent(Empty, { title: "No scripts yet", level: 2 }));
    const box = host.querySelector<HTMLElement>("[data-empty='plugin']");
    expect(box?.hasAttribute("data-compact")).toBe(false);
    expect(box?.className).toMatch(/justify-center/);
  });
});

describe("a progress bar's threshold mark", () => {
  it("is drawn at 0, the bar's start", () => {
    const host = mount(() => createComponent(Progress, { label: "Disk", progress: { value: 3, max: 10 }, mark: 0 }));
    const mark = host.querySelector<HTMLElement>(".ui-bar-mark");
    expect(mark).not.toBeNull();
    expect(mark?.style.insetInlineStart).toBe("calc(0% - 1px)");
  });
});

describe("a table of selectable rows", () => {
  const columns = [{ label: "Name", align: "start" as const }];

  function drawTable(selected: () => string) {
    return mount(() => createComponent(Table, {
      label: "Files",
      columns,
      get children() {
        return createComponent(For, {
          each: ["a", "b", "c"],
          children: (k: string) => createComponent(TableRow, {
            selectable: true,
            get selected() { return selected() === k; },
            "data-key": k,
            get children() { return createComponent(TableCell, { align: "start", children: k }); },
          }),
        });
      },
    }));
  }

  const rowOf = (host: HTMLElement, k: string) => host.querySelector<HTMLElement>(`tr[data-key="${k}"]`);

  it("is a grid with one tab stop, on the selected row", () => {
    const host = drawTable(() => "b");
    expect(host.querySelector("table")?.getAttribute("role")).toBe("grid");
    expect(["a", "b", "c"].map((k) => rowOf(host, k)?.tabIndex)).toEqual([-1, 0, -1]);
    expect(rowOf(host, "b")?.getAttribute("aria-selected")).toBe("true");
    expect(host.querySelector("table")?.hasAttribute("tabindex")).toBe(false);
  });

  it("holds the tab stop itself while no row is selected, and hands the focus to the first row", () => {
    const [selected] = createSignal("");
    const host = drawTable(selected);
    const table = host.querySelector("table");
    expect(table?.getAttribute("tabindex")).toBe("0");
    expect(["a", "b", "c"].map((k) => rowOf(host, k)?.tabIndex)).toEqual([-1, -1, -1]);
    table?.focus();
    expect(document.activeElement).toBe(rowOf(host, "a"));
    // The row focused holds the stop now; the table gives it up.
    expect(rowOf(host, "a")?.tabIndex).toBe(0);
    expect(table?.hasAttribute("tabindex")).toBe(false);
  });

  it("moves the stop with the arrows", () => {
    const host = drawTable(() => "a");
    rowOf(host, "a")?.focus();
    rowOf(host, "a")?.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true, cancelable: true }));
    expect(document.activeElement).toBe(rowOf(host, "b"));
    expect(["a", "b", "c"].map((k) => rowOf(host, k)?.tabIndex)).toEqual([-1, 0, -1]);
  });

  it("stays a plain table when no row is selectable", () => {
    const host = mount(() => createComponent(Table, { label: "Files", columns, get children() { return createComponent(TableRow, { get children() { return createComponent(TableCell, { align: "start", children: "a" }); } }); } }));
    expect(host.querySelector("table")?.hasAttribute("role")).toBe(false);
    expect(host.querySelector("tbody tr")?.hasAttribute("tabindex")).toBe(false);
  });
});

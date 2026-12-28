// @vitest-environment jsdom
// SelectList draws its first rows at mount and the rest in idle chunks (ui/lib/SelectList.tsx):
// every row ends up drawn, and what needs a row that is not drawn yet draws the rest at once.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { FIRST_ROWS, SelectList } from "../src/ui/lib/SelectList";

let dispose: (() => void) | undefined;
beforeAll(() => {
  // jsdom lays nothing out and has no scrollIntoView.
  Object.defineProperty(Element.prototype, "scrollIntoView", { configurable: true, value: () => undefined });
});
beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal("requestIdleCallback", undefined);
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const names = (count: number, prefix = "i") => Array.from({ length: count }, (_, i) => `${prefix}${String(i)}`);

function mountFlat(count: number, onSelectionChange?: (keys: string[]) => void) {
  const items = names(count);
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(SelectList<string>, { label: "Items", items, itemKey: (i) => i, children: (i) => i, onSelectionChange }), host);
  return { host, items };
}

function mountGrouped() {
  const groups = ["a", "b", "c"];
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(SelectList<string, string>, {
    label: "Items",
    groups,
    groupItems: (g) => names(70, g),
    groupLabel: (g) => `Group ${g}`,
    itemKey: (i) => i,
    children: (i) => i,
  }), host);
  return host;
}

const optionKeys = (host: HTMLElement) => [...host.querySelectorAll<HTMLElement>('[role="option"]')].map((el) => el.dataset.key);
const press = (el: Element, key: string, ctrl = false) => {
  el.dispatchEvent(new KeyboardEvent("keydown", { key, ctrlKey: ctrl, bubbles: true, cancelable: true }));
};

describe("progressive rows", () => {
  it("draws the first rows of a flat list at mount and every row after the timers", () => {
    const { host, items } = mountFlat(200);
    expect(optionKeys(host)).toEqual(items.slice(0, FIRST_ROWS));
    vi.runAllTimers();
    expect(optionKeys(host)).toEqual(items);
  });

  it("draws the first rows of a grouped list at mount and keeps its groups and labels", () => {
    const host = mountGrouped();
    expect(host.querySelectorAll('[role="option"]')).toHaveLength(FIRST_ROWS);
    vi.runAllTimers();
    const groups = [...host.querySelectorAll('[role="group"]')];
    expect(groups).toHaveLength(3);
    expect(groups.map((g) => g.querySelectorAll('[role="option"]').length)).toEqual([70, 70, 70]);
    expect(groups.map((g) => g.querySelector(".ui-select-group-label")?.textContent)).toEqual(["Group a", "Group b", "Group c"]);
    expect(optionKeys(host)).toEqual(["a", "b", "c"].flatMap((g) => names(70, g)));
  });

  it("focuses the last row on End right after mount, the row being drawn at once", async () => {
    const { host, items } = mountFlat(200);
    const first = host.querySelector<HTMLElement>('[role="option"]');
    first?.focus();
    press(first as HTMLElement, "End");
    await Promise.resolve();
    const last = host.querySelector<HTMLElement>(`[data-key="${items[199] ?? ""}"]`);
    expect(last).not.toBeNull();
    expect(document.activeElement).toBe(last);
    expect(last?.getAttribute("tabindex")).toBe("0");
    expect(last?.getAttribute("aria-selected")).toBe("false");
    expect(first?.getAttribute("tabindex")).toBe("-1");
    expect(host.querySelectorAll('[role="option"]')).toHaveLength(200);
  });

  it("selects every key on Ctrl+A right after mount", () => {
    const onSelectionChange = vi.fn<(keys: string[]) => void>();
    const { host } = mountFlat(200, onSelectionChange);
    press(host.querySelector('[role="option"]') as Element, "a", true);
    expect(onSelectionChange).toHaveBeenCalledTimes(1);
    expect(onSelectionChange.mock.calls[0]?.[0]).toHaveLength(200);
  });

  it("has one tab stop, the selected row, right after mount even when it is far down", () => {
    const host = document.createElement("div");
    document.body.append(host);
    const items = names(200, "k");
    dispose = render(() => createComponent(SelectList<string>, { label: "Items", items, itemKey: (i) => i, children: (i) => i, selected: ["k120"] }), host);
    const stops = host.querySelectorAll<HTMLElement>('[role="option"][tabindex="0"]');
    expect(stops).toHaveLength(1);
    expect(stops[0]?.dataset.key).toBe("k120");
  });

  it("holds back only the first page's rows past the first ones", () => {
    const host = document.createElement("div");
    document.body.append(host);
    const items = names(200);
    dispose = render(() => createComponent(SelectList<string>, { label: "Items", items, itemKey: (i) => i, children: (i) => i, pageSize: 50 }), host);
    expect(host.querySelectorAll('[role="option"]')).toHaveLength(FIRST_ROWS);
    vi.advanceTimersToNextTimer();
    expect(host.querySelectorAll('[role="option"]')).toHaveLength(50);
    expect(vi.getTimerCount()).toBe(0);
  });

  it("draws the whole new page when the page changes before the idle step ran", () => {
    const host = document.createElement("div");
    document.body.append(host);
    const [page, setPage] = createSignal(0);
    const items = names(200);
    dispose = render(() => createComponent(SelectList<string>, { label: "Items", items, itemKey: (i) => i, children: (i) => i, pageSize: 50, get page() { return page(); } }), host);
    expect(host.querySelectorAll('[role="option"]')).toHaveLength(FIRST_ROWS);
    setPage(1);
    expect(optionKeys(host)).toEqual(items.slice(50, 100));
  });

  it("draws the whole new page of a grouped list when the page changes before the idle step ran", () => {
    const host = document.createElement("div");
    document.body.append(host);
    const [page, setPage] = createSignal(0);
    dispose = render(() => createComponent(SelectList<string, string>, {
      label: "Items",
      groups: ["a", "b"],
      groupItems: (g) => names(100, g),
      groupLabel: (g) => g,
      itemKey: (i) => i,
      children: (i) => i,
      pageSize: 50,
      get page() { return page(); },
    }), host);
    expect(host.querySelectorAll('[role="option"]')).toHaveLength(FIRST_ROWS);
    setPage(1);
    expect(optionKeys(host)).toEqual(names(100, "a").slice(50));
  });

  it("draws a short list at once and schedules nothing", () => {
    const { host } = mountFlat(30);
    expect(host.querySelectorAll('[role="option"]')).toHaveLength(30);
    expect(vi.getTimerCount()).toBe(0);
  });
});

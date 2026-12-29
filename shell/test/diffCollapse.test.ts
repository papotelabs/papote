// @vitest-environment jsdom
// The folds of unchanged lines in `ui-diff` (diffCollapse.ts): both layouts fold, each bar reveals
// 20 lines toward a change or all of it, small folds have one button, the sides of `split` stay
// aligned, and `resolve` folds nothing. jsdom draws only the top of a tall document, so the folds
// are read from the state; the buttons of the first bar are clicked in the DOM.

import { Text } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { afterEach, describe, expect, it, vi } from "vitest";
import { foldButtons, foldedLines, revealFold, type FoldButton } from "../src/editor/diffCollapse";
import { createDiffEditors, type DiffEditors, type DiffSetup } from "../src/editor/diffEditors";

const lines = (n: number, change: Record<number, string> = {}): string => Array.from({ length: n }, (_, i) => change[i + 1] ?? `l${i + 1}`).join("\n");

const live: DiffEditors[] = [];
const hosts: HTMLElement[] = [];
afterEach(() => {
  for (const d of live.splice(0)) d.destroy();
  for (const h of hosts.splice(0)) h.remove();
});

type Views = { a?: EditorView; b: EditorView };

function mount(a: string, b: string, layout: "split" | "inline", resolve = false): Views {
  const host = document.createElement("div");
  document.body.append(host);
  hosts.push(host);
  const views: Partial<Views> = {};
  const setup: DiffSetup = {
    host, layout, a: Text.of(a.split("\n")), b: Text.of(b.split("\n")), aDoc: null, bDoc: null, resolve, language: [],
    onView: (side, view) => { views[side] = view; },
    keys: [], labels: { a: "A", b: "B" }, onChange: vi.fn(), onDesync: vi.fn(), onUse: vi.fn(), path: "f.txt", ask: null,
  };
  live.push(createDiffEditors(setup));
  return views as Views;
}

const reveal = (view: EditorView, index: number, how: "up" | "down" | "all"): void => {
  const fold = foldedLines(view.state)[index];
  if (!fold) throw new Error(`no fold ${index}`);
  revealFold(view, view.state.doc.line(fold.first).from, how);
};
const size = (f: { first: number; last: number } | undefined): number => (f ? f.last - f.first + 1 : 0);

const A = lines(100);
const B = lines(100, { 50: "CHANGED" });

describe("foldButtons", () => {
  const shown = (b: FoldButton): string => [b.arrow, b.text].filter(Boolean).join(" ");
  it("offers one button for 20 lines or fewer, the direction toward the change at an edge, all three in the middle", () => {
    expect(foldButtons(20, false, false).map(shown)).toEqual(["Show 20 lines"]);
    expect(foldButtons(46, true, false).map(shown)).toEqual(["↑ 20 lines", "All 46 lines"]);
    expect(foldButtons(46, false, true).map(shown)).toEqual(["↓ 20 lines", "All 46 lines"]);
    expect(foldButtons(46, false, false).map(shown)).toEqual(["↑ 20 lines", "↓ 20 lines", "All 46 lines"]);
    expect(foldButtons(46, true, true).map(shown)).toEqual(["All 46 lines"]);
  });
  it("gives each a name that holds its visible text and says what it unfolds, and where", () => {
    const all = [...foldButtons(46, false, false), ...foldButtons(6, false, false)];
    expect(all.map((b) => b.label)).toEqual([
      "Show 20 lines of unchanged text, upward from the change below", "Show 20 lines of unchanged text, downward from the change above",
      "Show all 46 lines of unchanged text here", "Show 6 lines of unchanged text here",
    ]);
    for (const b of all) expect(b.label.toLowerCase()).toContain(b.text.toLowerCase());
  });
});

describe.each(["split", "inline"] as const)("folds in the %s layout", (layout) => {
  it("folds the runs around a change, with a margin of 3 lines", () => {
    const { b } = mount(A, B, layout);
    const folds = foldedLines(b.state);
    expect(folds).toHaveLength(2);
    expect(folds[0]).toEqual({ first: 1, last: 46 });
    expect(folds[1]?.last).toBe(100);
    expect(folds[1]?.first).toBeGreaterThanOrEqual(54);
    expect(folds[1]?.first).toBeLessThanOrEqual(55);
  });

  it("draws the top fold with ↑ and All, no ↓", () => {
    const { b } = mount(A, B, layout);
    const bar = b.dom.querySelector(".cm-collapsedLines");
    expect([...(bar?.querySelectorAll("button") ?? [])].map((x) => x.textContent)).toEqual(["↑20 lines", "All 46 lines"]);
    expect(bar?.querySelector("button")?.getAttribute("aria-label")).toBe("Show 20 lines of unchanged text, upward from the change below");
    expect(bar?.querySelector("button > span[aria-hidden=true]")?.textContent).toBe("↑");
  });

  it("↑ reveals the last 20 lines of the fold", () => {
    const { b } = mount(A, B, layout);
    b.dom.querySelector<HTMLButtonElement>("button[data-reveal=up]")?.click();
    expect(foldedLines(b.state)[0]).toEqual({ first: 1, last: 26 });
    expect(b.contentDOM.textContent).toContain("l27");
    expect(b.dom.querySelector(".cm-collapsedLines")?.textContent).toContain("All 26 lines");
  });

  it("↓ reveals the first 20 lines of a fold below the change", () => {
    const { b } = mount(A, B, layout);
    const before = foldedLines(b.state)[1];
    reveal(b, 1, "down");
    const after = foldedLines(b.state)[1];
    expect(after?.first).toBe((before?.first ?? 0) + 20);
    expect(after?.last).toBe(100);
  });

  it("All opens the whole fold", () => {
    const { b } = mount(A, B, layout);
    reveal(b, 0, "all");
    expect(foldedLines(b.state)).toHaveLength(1);
    expect(b.contentDOM.textContent).toContain("l1l2");
  });

  it("a fold left with 20 lines or fewer has one button", () => {
    const { b } = mount(lines(100), lines(100, { 50: "X" }), layout);
    reveal(b, 0, "up");
    reveal(b, 0, "up");
    expect(size(foldedLines(b.state)[0])).toBe(6);
    expect(b.dom.querySelectorAll(".cm-collapsedLines")[0]?.textContent).toBe("Show 6 lines");
  });

  it("does not fold a short run", () => {
    const { b } = mount(lines(14), lines(14, { 7: "X" }), layout);
    expect(foldedLines(b.state)).toEqual([]);
  });

  it("folds nothing in resolve", () => {
    const { b } = mount(A, B, layout, true);
    expect(foldedLines(b.state)).toEqual([]);
    expect(b.dom.querySelector(".cm-collapsedLines")).toBeNull();
  });
});

describe("split", () => {
  it("folds the same runs on both sides, the changes shifting a's lines from b's", () => {
    const { a, b } = mount(lines(100), lines(100, { 50: "CHANGED" }).replace("l30\n", "l30\nnew1\nnew2\n"), "split");
    const sizes = (v: EditorView | undefined) => foldedLines((v as EditorView).state).map(size);
    expect(sizes(a)).toHaveLength(3);
    expect(sizes(a)).toEqual(sizes(b));
  });

  it("reveals the same lines on both sides, from either", () => {
    const { a, b } = mount(lines(100), lines(100, { 10: "X", 80: "Y" }).replace("l30\n", "l30\nnew1\nnew2\n"), "split");
    const av = a as EditorView;
    expect(foldedLines(av.state)).toHaveLength(foldedLines(b.state).length);
    reveal(b, 1, "up");
    reveal(av, 1, "down");
    const fa = foldedLines(av.state).map(size);
    expect(fa).toEqual(foldedLines(b.state).map(size));
    reveal(av, 0, "all");
    expect(foldedLines(b.state)).toHaveLength(foldedLines(av.state).length);
  });
});

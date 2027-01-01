// @vitest-environment jsdom
// The library's parts that keep their scroll place under `keep` (ui/lib/keptScroll.ts): a table,
// a code block, a blame, a commit list (its scrolling region's place), a select list, a virtual
// list and a Markdown document put the place back when drawn again; the owner's `scrollTo` wins;
// with no name nothing is kept.

import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { CodeBlock } from "../src/ui/lib/copy/Copy";
import { Table } from "../src/ui/lib/display";
import { Blame } from "../src/ui/lib/git/Blame";
import { CommitList } from "../src/ui/lib/git/CommitList";
import { scrollerOf } from "../src/ui/lib/keptScroll";
import { Markdown } from "../src/ui/lib/Markdown";
import { SelectList } from "../src/ui/lib/SelectList";
import { VirtualList, type RowInfo } from "../src/ui/lib/VirtualList";
import { keptKeys, scrollBy, stubLayout } from "./keptLayout";

let unstub: () => void = () => undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  unstub = stubLayout();
});
afterAll(() => { unstub(); vi.unstubAllGlobals(); });

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

/** Draws `part` in a fresh host (scrolling itself when `scrolls`), and answers the box `find` picks in it. */
function draw(part: () => JSX.Element, find: (host: HTMLElement) => Element | null, scrolls = false): HTMLElement {
  dispose?.();
  document.body.innerHTML = "";
  const host = document.createElement("div");
  if (scrolls) host.style.overflowY = "auto";
  document.body.append(host);
  dispose = render(part, host);
  const box = find(host);
  if (!(box instanceof HTMLElement)) throw new Error("no box");
  return box;
}

const copy = () => Promise.resolve(null);
const row = (index: number): RowInfo => ({ key: `k${String(index)}`, label: `row ${String(index)}`, depth: 0, expanded: null, dim: false, icon: undefined });
const virtual = (keep: string | undefined, scrollTo?: { seq: number; index: number; align: "start" }) => () => createComponent(VirtualList, {
  label: "Rows", tree: false, count: 100, density: "regular", multiselect: false, typeahead: false,
  selected: [], focusKey: undefined, scrollTo, domId: "v", keep,
  row, indexOfKey: (key) => Number(key.slice(1)), held: () => [], onRange: () => undefined,
  onSelect: () => undefined, onFocusKey: () => undefined, onActivate: () => undefined, onToggle: () => undefined,
  onMenu: () => undefined, onTypeaheadMiss: () => undefined,
});
const doc = (keep: string | undefined, scrollTo?: { seq: number; block: number; top: number }) => () => createComponent(Markdown, { text: "# One\n\nA line.\n\n## Two\n\nMore.", keep, scrollTo });

const parts: [string, (keep: string | undefined) => () => JSX.Element, (host: HTMLElement) => Element | null, boolean?][] = [
  ["a table", (keep) => () => createComponent(Table, { label: "T", columns: [], keep }), (h) => h.firstElementChild],
  ["a code block", (keep) => () => createComponent(CodeBlock, { text: "x", copy, keep }), (h) => h.querySelector("pre")],
  ["a blame", (keep) => () => createComponent(Blame, { label: "B", text: "a\nb", rows: [], keep }), (h) => h.querySelector("section")],
  ["a commit list, in its region", (keep) => () => createComponent(CommitList, { label: "C", commits: [{ hash: "a".repeat(40), subject: "s" }], keep }), (h) => h, true],
  ["a select list", (keep) => () => createComponent(SelectList<string>, { label: "S", items: ["a", "b"], itemKey: (x: string) => x, keep, children: (x: string) => x }), (h) => h.querySelector("[role=listbox]")],
  ["a virtual list", (keep) => virtual(keep), (h) => h.querySelector("[role=listbox]")],
  ["a Markdown document", (keep) => doc(keep), (h) => h.firstElementChild],
];

describe("a kept scroll place", () => {
  for (const [what, part, find, scrolls] of parts) {
    it(`of ${what} is put back when drawn again`, () => {
      scrollBy(draw(part("place"), find, scrolls), 240);
      expect(keptKeys()).toEqual(["papote.ui.element:place#scroll"]);
      expect(draw(part("place"), find, scrolls).scrollTop).toBe(240);
    });

    it(`of ${what} is not kept with no name`, () => {
      scrollBy(draw(part(undefined), find, scrolls), 240);
      expect(keptKeys()).toEqual([]);
      expect(draw(part(undefined), find, scrolls).scrollTop).toBe(0);
    });
  }

  it("yields to the owner's scrollTo, in a virtual list and in a document", async () => {
    const list = (h: HTMLElement) => h.querySelector("[role=listbox]");
    scrollBy(draw(virtual("rows"), list), 240);
    expect(draw(virtual("rows", { seq: 1, index: 0, align: "start" }), list).scrollTop).toBe(0);
    const root = (h: HTMLElement) => h.firstElementChild;
    scrollBy(draw(doc("doc"), root), 240);
    // jsdom's boxes never move, so the first block reads as starting where the box is scrolled to
    // (240): 100 px above it is 140, where only the owner's place can bring it.
    const box = draw(doc("doc", { seq: 1, block: 0, top: -100 }), root);
    await vi.waitFor(() => { expect(box.scrollTop).toBe(140); });
  });

  it("of a box that does not scroll is its nearest scrolling ancestor's, or none", () => {
    const outer = document.createElement("div");
    outer.style.overflowX = "auto";
    const inner = document.createElement("div");
    outer.append(inner);
    document.body.append(outer);
    expect(scrollerOf(inner)).toBe(outer);
    expect(scrollerOf(outer)).toBe(outer);
    const alone = document.createElement("div");
    document.body.append(alone);
    expect(scrollerOf(alone)).toBeNull();
  });
});

// @vitest-environment jsdom
// Long lines in `ui-diff` (diffEditors.ts, diffLevel.ts): they wrap unless the view says no, in both
// layouts; in `split` the two sides get the same text width (an empty gutter column on the narrower
// side) and are levelled again after every height change, so a line that wraps on one side only
// leaves the next ones level; and moving to a removal, shown on side a, makes it the change at hand.

import { MergeView } from "@codemirror/merge";
import { Text } from "@codemirror/state";
import { lineNumbers, type EditorView } from "@codemirror/view";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { createDiffEditors, type DiffEditors, type DiffSetup } from "../src/editor/diffEditors";
import { levelSides } from "../src/editor/diffLevel";
import { stubLayout } from "./editorMount";

beforeAll(stubLayout);

const live: { destroy(): void }[] = [];
const hosts: HTMLElement[] = [];
afterEach(() => {
  vi.restoreAllMocks();
  for (const d of live.splice(0)) d.destroy();
  for (const h of hosts.splice(0)) h.remove();
});

function hostEl(): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  hosts.push(host);
  return host;
}

type Views = { a?: EditorView; b: EditorView };

function mount(a: string, b: string, layout: "split" | "inline", wrap?: boolean): { views: Views; editors: DiffEditors } {
  const views: Partial<Views> = {};
  const setup: DiffSetup = {
    host: hostEl(), layout, a: Text.of(a.split("\n")), b: Text.of(b.split("\n")), aDoc: null, bDoc: null, resolve: false, language: [],
    onView: (side, view) => { views[side] = view; },
    keys: [], labels: { a: "A", b: "B" }, onChange: vi.fn(), onDesync: vi.fn(), onUse: vi.fn(), path: "f.txt", ask: null,
    ...(wrap === undefined ? {} : { wrap }),
  };
  const editors = createDiffEditors(setup);
  live.push(editors);
  return { views: views as Views, editors };
}

const wraps = (view: EditorView | undefined): boolean => view?.contentDOM.classList.contains("cm-lineWrapping") === true;

describe.each(["split", "inline"] as const)("long lines in the %s layout", (layout) => {
  it("wrap unless the view says no", () => {
    const { views } = mount("one\ntwo", "one\nTWO", layout);
    expect(wraps(views.b)).toBe(true);
    if (layout === "split") expect(wraps(views.a)).toBe(true);
  });

  it("do not wrap with wrap: false", () => {
    const { views } = mount("one\ntwo", "one\nTWO", layout, false);
    expect(wraps(views.b)).toBe(false);
    if (layout === "split") expect(wraps(views.a)).toBe(false);
  });
});

describe("the two sides of a split", () => {
  const spacer = (view: EditorView): HTMLElement => {
    const el = view.dom.querySelector<HTMLElement>(".cm-gutters .cm-levelGutter");
    if (!el) throw new Error("no levelling column");
    return el;
  };

  function merged(): MergeView {
    const merge = new MergeView({
      parent: hostEl(),
      a: { doc: "one\ntwo", extensions: [lineNumbers()] },
      b: { doc: "one\nTWO", extensions: [lineNumbers()] },
      // One column a side, the line numbers: the widths below are each side's whole gutter.
      gutter: false,
    });
    live.push(merge);
    return merge;
  }

  /** jsdom lays nothing out: each side's own gutter column measures what `widths` says. */
  function gutterWidths(merge: MergeView, widths: { a: number; b: number }): void {
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      if (!this.classList.contains("cm-gutter") || this.classList.contains("cm-levelGutter")) return new DOMRect(0, 0, 0, 0);
      return new DOMRect(0, 0, merge.a.dom.contains(this) ? widths.a : widths.b, 10);
    });
  }

  it("get the same gutter width: an empty column on the narrower side, as wide as what it lacks", async () => {
    const merge = merged();
    gutterWidths(merge, { a: 20, b: 31.5 });
    levelSides(merge);
    await vi.waitFor(() => {
      expect(spacer(merge.a).style.inlineSize).toBe("11.5px");
      expect(spacer(merge.b).style.inlineSize).toBe("0px");
    });
    expect(spacer(merge.a)).toBe(merge.a.dom.querySelector(".cm-gutters")?.firstElementChild);
  });

  it("follow a side whose gutters widen (its line numbers gain a digit)", async () => {
    const merge = merged();
    const widths = { a: 20, b: 20 };
    gutterWidths(merge, widths);
    levelSides(merge);
    await vi.waitFor(() => { expect(spacer(merge.a).style.inlineSize).toBe("0px"); });
    widths.a = 28;
    merge.a.dispatch({ changes: { from: 0, insert: "zero\n" } });
    await vi.waitFor(() => {
      expect(spacer(merge.b).style.inlineSize).toBe("8px");
      expect(spacer(merge.a).style.inlineSize).toBe("0px");
    });
  });

  it("are levelled again whenever a height changes, which the library alone may skip", () => {
    const merge = merged();
    levelSides(merge);
    const levelled = vi.spyOn(merge, "reconfigure");
    merge.b.dispatch({ changes: { from: 0, insert: "new\n".repeat(40) } });
    expect(levelled).toHaveBeenCalledWith({});
  });
});

describe("moving to a change", () => {
  it("shows a removal on side a, and makes it the change at hand", () => {
    const { views, editors } = mount("one\ntwo\nthree\nfour\nfive", "ONE\ntwo\nfour\nfive", "split");
    expect(editors.chunks()).toHaveLength(2);
    const focused: EditorView[] = [];
    editors.show(0, (side) => { focused.push(side); });
    expect(editors.cursorHunk()).toBe(0);
    editors.show(1, (side) => { focused.push(side); });
    expect(focused).toEqual([views.b, views.a]);
    expect(views.a?.state.selection.main.head).toBe("one\ntwo\n".length);
    expect(editors.cursorHunk()).toBe(1);
  });

  it("shows a removal in the one editor of inline", () => {
    const { views, editors } = mount("one\ntwo\nthree\nfour\nfive", "ONE\ntwo\nfour\nfive", "inline");
    const focused: EditorView[] = [];
    editors.show(1, (side) => { focused.push(side); });
    expect(focused).toEqual([views.b]);
    expect(editors.cursorHunk()).toBe(1);
  });
});

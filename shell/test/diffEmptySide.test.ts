// @vitest-environment jsdom
// A side with no text in `ui-diff` (diffEditors.ts, diffMap.ts, diffLook.ts): a new file against
// "Nothing" (QA: an empty red "removed" line above its one added line in Unified, a line 1 on the
// "Nothing" side in Split). `@codemirror/merge` counts the empty document as one empty line the
// change replaces; that line is neither numbered nor marked, and the change is an addition.

import { Text } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { createDiffEditors, type DiffEditors, type DiffSetup } from "../src/editor/diffEditors";
import { stubLayout } from "./editorMount";

beforeAll(stubLayout);

const live: { destroy(): void }[] = [];
afterEach(() => {
  for (const d of live.splice(0)) d.destroy();
  document.body.innerHTML = "";
});

function mount(a: string, b: string, layout: "split" | "inline"): { views: { a?: EditorView; b?: EditorView }; editors: DiffEditors } {
  const views: { a?: EditorView; b?: EditorView } = {};
  const host = document.createElement("div");
  document.body.append(host);
  const setup: DiffSetup = {
    host, layout, a: Text.of(a.split("\n")), b: Text.of(b.split("\n")), aDoc: null, bDoc: null, resolve: false, language: [],
    onView: (side, view) => { views[side] = view; },
    keys: [], labels: { a: "Nothing", b: "Working folder" }, onChange: vi.fn(), onDesync: vi.fn(), onUse: vi.fn(), path: "qa-tmp.txt", ask: null,
  };
  const editors = createDiffEditors(setup);
  live.push(editors);
  return { views, editors };
}

const numbers = (view: EditorView | undefined): string[] =>
  [...(view?.dom.querySelectorAll(".cm-lineNumbers .cm-gutterElement") ?? [])].map((el) => el.textContent).filter((t) => t !== "");

describe("a new file against Nothing", () => {
  it("in Split numbers no line on the Nothing side and marks it as holding no line", () => {
    const { views, editors } = mount("", "hello from QA", "split");
    expect(numbers(views.a)).toEqual([]);
    expect(views.a?.dom.hasAttribute("data-diff-empty")).toBe(true);
    expect(views.b?.dom.hasAttribute("data-diff-empty")).toBe(false);
    expect(numbers(views.b)).toContain("1");
    expect(editors.marks().map((m) => m.kind)).toEqual(["added"]);
  });

  it("in Unified marks the removed part of a side with no text, which diffLook.ts hides", () => {
    const { views, editors } = mount("", "hello from QA", "inline");
    expect(views.b?.dom.hasAttribute("data-diff-a-empty")).toBe(true);
    expect(editors.marks().map((m) => m.kind)).toEqual(["added"]);
  });

  it("keeps the marks of a side that has text", () => {
    const { views, editors } = mount("hello", "hello from QA", "inline");
    expect(views.b?.dom.hasAttribute("data-diff-a-empty")).toBe(false);
    expect(editors.marks().map((m) => m.kind)).toEqual(["modified"]);
  });

  it("makes a deleted file a removal, its empty side unmarked", () => {
    const { views, editors } = mount("bye", "", "split");
    expect(views.b?.dom.hasAttribute("data-diff-empty")).toBe(true);
    expect(numbers(views.b)).toEqual([]);
    expect(editors.marks().map((m) => m.kind)).toEqual(["removed"]);
  });
});

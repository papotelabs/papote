// @vitest-environment jsdom
// The place an editor was left at (editor/EditorSurface.tsx, `doc.scroll`): asked of the view drawn
// again once the widget's own extensions are in. Given as the view's `scrollTo` it was forgotten:
// those extensions bring the editor's phrases, and CodeMirror draws a view whose phrases change
// from scratch. A file with unsaved edits, whose place only the shell keeps, reopened at its top.

import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { CodeEditor } from "../src/editor/CodeEditor";
import { cleanMounts, mountPart, names, storedDoc, stubLayout, viewIn, type Answer } from "./editorMount";

beforeAll(stubLayout);
afterEach(cleanMounts);

const TEXT = `${Array.from({ length: 80 }, (_, i) => `line ${String(i + 1)}`).join("\n")}\n`;
const open: Answer = () => ({ version: "v1", size: TEXT.length, lines: TEXT.split("\n").length, eol: "\n", encoding: "utf-8", mode: "buffer", text: TEXT });
const editor = (doc: string) => mountPart(CodeEditor, "ui-code-editor", { doc, path: "a.txt", source: "ed" }, { "ed.open": open });

describe("an editor drawn again", () => {
  it("is scrolled to the place it was left at", async () => {
    const first = editor("place1");
    await vi.waitFor(() => { expect(names(first.events)).toContain("ready"); });
    first.unmount();
    const doc = storedDoc("place1");
    const pos = doc.state?.doc.line(30).from ?? 0;
    doc.scroll = { pos, top: 6, left: 0 };

    const again = editor("place1");
    await vi.waitFor(() => { expect(names(again.events)).toContain("ready"); });
    const view = viewIn(again.host);
    // jsdom lays nothing out: given a height, the scroller is one CodeMirror's measure scrolls.
    Object.defineProperty(view.scrollDOM, "clientHeight", { configurable: true, value: 200 });
    view.requestMeasure();
    // The line's top, 6 px above the scroller's top (which jsdom puts at 0, the text at `documentTop`).
    await vi.waitFor(() => { expect(view.scrollDOM.scrollTop).toBe(view.lineBlockAt(pos).top + 6 + view.documentTop); });
    expect(view.scrollDOM.scrollTop).toBeGreaterThan(0);
  });
});

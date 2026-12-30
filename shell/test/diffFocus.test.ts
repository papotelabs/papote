// @vitest-environment jsdom
// The focus of `ui-diff` (DiffView.tsx) and the keys around it, as the Git Review screen uses it
// (`controls: false`, `next-hunk` sent when a file opens): a view's own `next-hunk` shows the change
// without taking the focus when the view draws the controls, and still focuses with the
// component's bar; a character key pressed in the read-only text runs the single-key command of
// the scope around, but not in a diff being resolved; the editor's ring is for keyboard focus only.

import type { EditorView } from "@codemirror/view";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { CodeEditor } from "../src/editor/CodeEditor";
import { DiffView } from "../src/editor/DiffView";
import { noteKeyModality, QUIET_FOCUS } from "../src/editor/focusRing";
import { resolveKey, scopeChain, type KeyCommandDef } from "../src/keys/keymap";
import { isTextField } from "../src/keys/typing";
import { stubContentEditable } from "./contentEditable";
import { cleanMounts, keepTrack, mountPart, stubLayout, viewsIn, type Answer, type Mounted } from "./editorMount";

beforeAll(() => {
  stubLayout();
  stubContentEditable();
});
afterEach(cleanMounts);

const A = "one\ntwo\nthree\nfour\n";
const B = "one\nTWO\nthree\nFOUR\n";
const open = (text: string): Answer => () => ({ version: "v1", size: text.length, lines: text.split("\n").length, eol: "\n", encoding: "utf-8", mode: "buffer", text });
const sides = { "ed.open": (args: Record<string, unknown>) => open(args.side === "a" ? A : B)(args) };

const diff = (props: Record<string, unknown> = {}): Mounted => mountPart(DiffView, "ui-diff", {
  path: "a.txt",
  a: { source: "ed", args: { side: "a" }, label: "Saved" },
  b: { source: "ed", args: { side: "b" }, label: "Now" },
  ...props,
}, sides);

/** The diff's two sides once drawn, focusable in jsdom, with the focus on nothing. */
async function drawnSides(m: Mounted): Promise<[EditorView, EditorView]> {
  await vi.waitFor(() => { expect(viewsIn(m.host)).toHaveLength(2); });
  const [a, b] = viewsIn(m.host);
  if (!a || !b) throw new Error("no sides");
  for (const v of [a, b]) v.contentDOM.tabIndex = 0;
  if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
  return [a, b];
}

/** A resolve diff: its b is a document an editor of the view opened. */
async function resolving(doc: string): Promise<Mounted> {
  keepTrack(doc);
  const editor = mountPart(CodeEditor, "ui-code-editor", { doc, path: "a.txt", source: "ed" }, { "ed.open": open(B), "ed.live": () => ({ results: [] }) });
  await vi.waitFor(() => { expect(viewsIn(editor.host)).toHaveLength(1); });
  return diff({ mode: "resolve", controls: false, b: { doc, label: "Yours" } });
}

describe("a view's next-hunk", () => {
  it("shows the change without taking the focus when the view draws the controls (controls: false)", async () => {
    const m = diff({ controls: false, fill: true });
    const [a, b] = await drawnSides(m);
    m.command("next-hunk");
    expect(b.state.selection.main.head).toBe(4);
    expect(document.activeElement).not.toBe(b.contentDOM);
    expect(document.activeElement).not.toBe(a.contentDOM);
  });

  it("still focuses the change's side under the component's own bar (controls: true)", async () => {
    const m = diff({ controls: true });
    const [, b] = await drawnSides(m);
    m.command("next-hunk");
    expect(b.state.selection.main.head).toBe(4);
    expect(document.activeElement).toBe(b.contentDOM);
  });

  it("leaves the person's own Next focusing the side with controls: false", async () => {
    const m = diff({ controls: false });
    const [, b] = await drawnSides(m);
    b.contentDOM.focus();
    b.contentDOM.dispatchEvent(new KeyboardEvent("keydown", { key: "F7", code: "F7", bubbles: true, cancelable: true }));
    expect(b.state.selection.main.head).toBe(4);
    expect(document.activeElement).toBe(b.contentDOM);
  });
});

describe("a single-key command from the diff's text", () => {
  const viewed: KeyCommandDef = {
    owner: "git", ownerName: "Git", id: "review-viewed", title: "Viewed", scope: "git.review", defaults: ["V"], locked: false, palette: true,
  };
  const resolved = (from: Element, press: string) => resolveKey([viewed], new Map(), scopeChain(from), press, isTextField(from, press), false);

  it("fires from a read-only diff the person clicked into", async () => {
    const m = diff({ controls: false });
    m.host.dataset.keyScope = "git.review";
    const [a, b] = await drawnSides(m);
    expect(resolved(b.contentDOM, "V")).toBe(viewed);
    expect(resolved(a.contentDOM, "V")).toBe(viewed);
  });

  it("does not fire from a diff being resolved, on either side", async () => {
    const m = await resolving("focus-resolve-doc");
    m.host.dataset.keyScope = "git.review";
    const [a, b] = await drawnSides(m);
    expect(b.contentDOM.hasAttribute("aria-readonly")).toBe(false);
    expect(resolved(b.contentDOM, "V")).toBeNull();
    expect(resolved(a.contentDOM, "V")).toBeNull();
  });
});

describe("the editor's focus ring", () => {
  it("is drawn on read-only text the keyboard focused, not on text clicked into", async () => {
    const [, b] = await drawnSides(diff({ controls: false }));
    noteKeyModality(false);
    b.contentDOM.focus();
    expect(b.dom.hasAttribute(QUIET_FOCUS)).toBe(true);
    b.contentDOM.blur();
    expect(b.dom.hasAttribute(QUIET_FOCUS)).toBe(false);
    noteKeyModality(true);
    b.contentDOM.focus();
    expect(b.dom.hasAttribute(QUIET_FOCUS)).toBe(false);
  });

  it("stays on editable text however it was focused", async () => {
    const [, b] = await drawnSides(await resolving("focus-ring-doc"));
    noteKeyModality(false);
    b.contentDOM.focus();
    expect(b.dom.hasAttribute(QUIET_FOCUS)).toBe(false);
  });
});

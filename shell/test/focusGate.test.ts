// @vitest-environment jsdom
// A plugin's view moves the focus only when the focus is already in it, on nothing, or just after
// the person's key or click in it (src/ui/lib/focusGate.ts): a status item or a card cannot take
// the typing from the Composer or a Decline reason. Checked on the paths views use: a field's
// `autoFocus` (and a tab's rename field, which goes through the same autoFocusField), the code
// editor's `select` and `focus` commands, and the terminal's `focus` (focusForView's rule).
//
// jsdom draws nothing, so a field is made to look drawn (getClientRects), and the editor's content
// is given a tabindex (jsdom focuses only what has one).

import { EditorView } from "@codemirror/view";
import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { focusForEditorView, selectForView } from "../src/editor/reveal";
import { autoFocusField } from "../src/ui/lib/autoFocus";
import { focusForView, forgetGesture, GESTURE_MS, noteGesture, viewMayFocus } from "../src/ui/lib/focusGate";

/** The person's text box (the Composer) and a view's root, with a button in it. */
function page() {
  document.body.innerHTML = '<textarea id="composer"></textarea><section id="view"><button id="inside">Go</button></section>';
  const composer = document.getElementById("composer") as HTMLTextAreaElement;
  const view = document.getElementById("view") as HTMLElement;
  const inside = document.getElementById("inside") as HTMLButtonElement;
  return { composer, view, inside };
}

/** A view's field, drawn: jsdom has no layout, so it is told it has a box. */
function fieldIn(parent: Element): HTMLInputElement {
  const field = document.createElement("input");
  field.value = "name";
  field.getClientRects = () => [new DOMRect(0, 0, 100, 20)] as unknown as DOMRectList;
  parent.append(field);
  return field;
}

/** Runs autoFocusField in an owner and lets its frame run. */
async function autoFocus(field: HTMLInputElement, root: Element): Promise<() => void> {
  const dispose = createRoot((d) => {
    autoFocusField(field, () => root);
    return d;
  });
  await new Promise((resolve) => requestAnimationFrame(resolve));
  return dispose;
}

beforeEach(() => { forgetGesture(); });
afterEach(() => { document.body.innerHTML = ""; vi.restoreAllMocks(); });

describe("viewMayFocus", () => {
  it("refuses while the person types elsewhere, and allows from nothing or from inside the view", () => {
    const { composer, view, inside } = page();
    const target = fieldIn(view);
    composer.focus();
    expect(viewMayFocus(target, view)).toBe(false);
    inside.focus();
    expect(viewMayFocus(target, view)).toBe(true);
    inside.blur();
    expect(document.activeElement).toBe(document.body);
    expect(viewMayFocus(target, view)).toBe(true);
  });

  it("allows within a second of the person's press in the view, not after, nor for a press elsewhere", () => {
    const { composer, view, inside } = page();
    const target = fieldIn(view);
    composer.focus();
    noteGesture(composer);
    expect(viewMayFocus(target, view)).toBe(false);
    noteGesture(inside);
    expect(viewMayFocus(target, view)).toBe(true);
    noteGesture(inside, performance.now() - GESTURE_MS - 1);
    expect(viewMayFocus(target, view)).toBe(false);
  });

  it("lets a field of an open dialog take the focus as it opens", () => {
    const { composer, view } = page();
    const dialog = document.createElement("dialog");
    dialog.setAttribute("open", "");
    view.append(dialog);
    const target = fieldIn(dialog);
    composer.focus();
    expect(viewMayFocus(target, view)).toBe(true);
  });

  it("refuses a view with no root drawn unless nothing has the focus", () => {
    const { composer, view } = page();
    const target = fieldIn(view);
    composer.focus();
    expect(viewMayFocus(target, undefined)).toBe(false);
    expect(focusForView(target, undefined, () => { target.focus(); })).toBe(false);
    expect(document.activeElement).toBe(composer);
  });
});

describe("a view's autoFocus (fields, a tab's rename)", () => {
  it("does not take the focus from a text box elsewhere", async () => {
    const { composer, view } = page();
    composer.focus();
    const field = fieldIn(view);
    const dispose = await autoFocus(field, view);
    expect(document.activeElement).toBe(composer);
    dispose();
  });

  it("does not take it for a hidden view either", async () => {
    const { composer, view } = page();
    composer.focus();
    const field = fieldIn(view);
    field.getClientRects = () => [] as unknown as DOMRectList;
    const dispose = await autoFocus(field, view);
    expect(document.activeElement).toBe(composer);
    dispose();
  });

  it("takes it, its text selected, when the focus is inside the view", async () => {
    const { view, inside } = page();
    inside.focus();
    const field = fieldIn(view);
    const dispose = await autoFocus(field, view);
    expect(document.activeElement).toBe(field);
    expect([field.selectionStart, field.selectionEnd]).toEqual([0, 4]);
    dispose();
  });
});

describe("a view's editor commands", () => {
  /** A code editor in the view, its text drawn. */
  function editorIn(view: Element): EditorView {
    const parent = document.createElement("div");
    view.append(parent);
    return new EditorView({
      doc: "one\ntwo\nthree",
      parent,
      extensions: [EditorView.contentAttributes.of({ tabindex: "0" })],
    });
  }
  const at = (line: number, col: number) => ({ line, col });

  it("select sets the selection but leaves the focus in the text box elsewhere", () => {
    const { composer, view } = page();
    const editor = editorIn(view);
    composer.focus();
    selectForView(editor, { anchor: at(2, 0), head: at(2, 3), focus: true, scroll: false }, view);
    expect({ from: editor.state.selection.main.from, to: editor.state.selection.main.to }).toEqual({ from: 4, to: 7 });
    expect(document.activeElement).toBe(composer);
    focusForEditorView(editor, view);
    expect(document.activeElement).toBe(composer);
    editor.destroy();
  });

  it("select and focus take the focus when it is inside the view", () => {
    const { view, inside } = page();
    const editor = editorIn(view);
    inside.focus();
    selectForView(editor, { anchor: at(1, 0), head: null, focus: true, scroll: false }, view);
    expect(editor.hasFocus).toBe(true);
    inside.focus();
    focusForEditorView(editor, view);
    expect(editor.hasFocus).toBe(true);
    editor.destroy();
  });
});

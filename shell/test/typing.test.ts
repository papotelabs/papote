// @vitest-environment jsdom
// Whether a key pressed where the focus is counts as typing (keys/typing.ts): every field and an
// editable editor, whatever the key; a read-only CodeMirror only for the keys that move, select or
// edit there, never for a character key, so a single-key command of the scope around still fires.

import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { typesCharacter } from "../src/keys/chord";
import { isTextField, TYPING_REGION } from "../src/keys/typing";
import { stubContentEditable } from "./contentEditable";

beforeAll(stubContentEditable);

const views: EditorView[] = [];
afterEach(() => {
  for (const v of views.splice(0)) v.destroy();
  document.body.replaceChildren();
});

function editor(readOnly: boolean, parent: HTMLElement = document.body): HTMLElement {
  const view = new EditorView({ state: EditorState.create({ doc: "one\ntwo\n", extensions: EditorState.readOnly.of(readOnly) }), parent });
  views.push(view);
  return view.contentDOM;
}

describe("isTextField", () => {
  it("frees a character key in a read-only CodeMirror, as CodeMirror marks it (aria-readonly)", () => {
    const content = editor(true);
    expect(content.getAttribute("aria-readonly")).toBe("true");
    for (const key of ["V", "J", "/", "Shift+N"]) expect(isTextField(content, key)).toBe(false);
  });

  it("keeps the keys that move, select or edit as typing in a read-only CodeMirror", () => {
    const content = editor(true);
    for (const key of ["ArrowDown", "Shift+ArrowUp", "Home", "PageDown", "Space", "Enter", "Delete", "Backspace", "F2", "Mod+C", "Mod+F"]) {
      expect(isTextField(content, key)).toBe(true);
    }
    expect(isTextField(content)).toBe(true);
  });

  it("keeps every key as typing in an editable CodeMirror", () => {
    const content = editor(false);
    expect(content.hasAttribute("aria-readonly")).toBe(false);
    for (const key of ["V", "/", "ArrowDown"]) expect(isTextField(content, key)).toBe(true);
  });

  it("keeps a read-only CodeMirror inside a typing region (a diff being resolved) as typing", () => {
    const region = document.createElement("section");
    region.setAttribute(TYPING_REGION, "");
    document.body.append(region);
    expect(isTextField(editor(true, region), "V")).toBe(true);
  });

  it("keeps every ordinary field as typing, read-only or not, and nothing else", () => {
    const input = document.createElement("input");
    const readOnly = document.createElement("input");
    readOnly.readOnly = true;
    const area = document.createElement("textarea");
    const check = document.createElement("input");
    check.type = "checkbox";
    const div = document.createElement("div");
    div.setAttribute("contenteditable", "true");
    div.setAttribute("aria-readonly", "false");
    document.body.append(input, readOnly, area, check, div);
    for (const el of [input, readOnly, area, div]) expect(isTextField(el, "V")).toBe(true);
    expect(isTextField(check, "V")).toBe(false);
    expect(isTextField(document.createElement("button"), "V")).toBe(false);
    expect(isTextField(null, "V")).toBe(false);
  });
});

describe("typesCharacter", () => {
  it("is a letter, a digit or punctuation with Shift at most", () => {
    for (const key of ["V", "7", "/", "Shift+V", "Shift+/"]) expect(typesCharacter(key)).toBe(true);
    for (const key of ["Space", "Enter", "ArrowLeft", "F7", "Mod+V", "Alt+V", "Ctrl+Shift+V", "Esc"]) expect(typesCharacter(key)).toBe(false);
  });
});

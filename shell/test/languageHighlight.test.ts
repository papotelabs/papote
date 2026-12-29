// @vitest-environment jsdom
// The editor's languages colour their text (languages.ts, theme.ts). Guards one way they stop: two
// copies of `@lezer/common` installed at once (a dependency bump of 2026-12-19 left
// `@lezer/highlight` and `@codemirror/language` on one and the Markdown parser on another). Each
// copy numbers its node props from zero, so the highlighter read another prop's value as its style
// rule, and CodeMirror's highlighting crashed with "tags is not iterable": Markdown, in the editor
// and in every diff, lost its colours.

import { EditorView } from "@codemirror/view";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { loadLanguage, type LanguageId } from "../src/editor/languages";
import { editorTheme } from "../src/editor/theme";
import { stubLayout } from "./editorMount";

beforeAll(stubLayout);

const views: EditorView[] = [];
afterEach(() => {
  vi.restoreAllMocks();
  for (const v of views.splice(0)) v.destroy();
  document.body.innerHTML = "";
});

const SAMPLES: [LanguageId, string, string][] = [
  ["markdown", "a.md", "# Title\n\nSome *emphasis*, a [link](https://example.com) and `code`.\n\n- item\n"],
  ["rust", "a.rs", "// note\nfn main() {\n    let n = 1;\n}\n"],
  ["typescript", "a.ts", "// note\nexport const n: number = 1;\n"],
  ["json", "a.json", "{ \"a\": true, \"b\": [1, null] }\n"],
  ["toml", "a.toml", "# note\n[package]\nname = \"x\"\n"],
];

describe("the editor's languages", () => {
  it.each(SAMPLES)("colour %s without crashing the highlighter", async (id, path, doc) => {
    const crashed = vi.spyOn(console, "error").mockImplementation(() => undefined);
    const parent = document.createElement("div");
    document.body.append(parent);
    const view = new EditorView({ parent, doc, extensions: [await loadLanguage(id, path), editorTheme] });
    views.push(view);
    expect(crashed).not.toHaveBeenCalled();
    // A coloured token is a span with the highlight style's class inside a line.
    expect(view.contentDOM.querySelectorAll(".cm-line span[class]").length).toBeGreaterThan(0);
  });
});

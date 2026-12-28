// @vitest-environment jsdom
// Markdown in the editor is highlighted, through the real language loading (languages.ts) and the
// real highlight style (theme.ts). It used to crash CodeMirror's highlighter with "tags is not
// iterable" and lose its styling: two copies of @lezer/common were installed, each numbering its
// node props from zero, so lang-markdown's heading-level prop (one copy) had the id of
// @lezer/highlight's style-rule prop (the other), and a heading's level was read as its rule
// (test/scripts/lezerCommonOnce.test.ts keeps the copies at one).

import { forceParsing } from "@codemirror/language";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { loadLanguage } from "../src/editor/languages";
import { editorTheme } from "../src/editor/theme";
import { stubLayout } from "./editorMount";

const MARKDOWN = [
  "# Title",
  "",
  "Some *emphasis*, **strong** and a [link](https://example.com).",
  "",
  "- one",
  "- two",
  "",
  "| a | b |",
  "| - | - |",
  "| 1 | 2 |",
  "",
  "```ts",
  "const x = 1;",
  "```",
  "",
  "<div class=\"note\">html</div>",
  "",
  "## Second",
  "",
].join("\n");

beforeAll(stubLayout);
afterEach(() => { document.body.innerHTML = ""; });

/** The text drawn with the editor's theme and `path`'s language; `crashes` are what CodeMirror's plugins threw. */
async function drawn(path: string, id: "markdown" | "typescript", text: string): Promise<{ view: EditorView; crashes: unknown[] }> {
  const crashes: unknown[] = [];
  const language = await loadLanguage(id, path);
  const state = EditorState.create({ doc: text, extensions: [editorTheme, language, EditorView.exceptionSink.of((e) => crashes.push(e))] });
  const view = new EditorView({ state, parent: document.body });
  forceParsing(view, text.length, 5000);
  return { view, crashes };
}

/** The styled spans of the line starting with `start`: their texts. */
function styledIn(view: EditorView, start: string): string[] {
  const line = Array.from(view.contentDOM.querySelectorAll(".cm-line")).find((l) => l.textContent.startsWith(start));
  return Array.from(line?.querySelectorAll("span[class]") ?? []).map((s) => s.textContent);
}

describe("Markdown in the editor", () => {
  it("is highlighted without crashing the highlighter", async () => {
    const { view, crashes } = await drawn("notes.md", "markdown", MARKDOWN);
    expect(crashes).toEqual([]);
    expect(styledIn(view, "# Title").join("")).toBe("# Title");
    expect(styledIn(view, "## Second").join("")).toBe("## Second");
    const body = styledIn(view, "Some ");
    expect(body).toContain("*emphasis*");
    expect(body).toContain("**strong**");
    expect(body.join(" ")).toContain("https://example.com");
    expect(styledIn(view, "<div").length).toBeGreaterThan(0);
    view.destroy();
  });

  it("leaves TypeScript highlighted too", async () => {
    const { view, crashes } = await drawn("a.ts", "typescript", "const x: number = 1;\n");
    expect(crashes).toEqual([]);
    expect(styledIn(view, "const")).toContain("const");
    view.destroy();
  });
});

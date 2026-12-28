// @vitest-environment jsdom
// Markdown in the editor is highlighted, through the real language loading (languages.ts) and
// highlight style (theme.ts). It used to crash CodeMirror's highlighter ("tags is not iterable")
// and lose its styling: of two copies of @lezer/common, each numbering its node props from zero,
// lang-markdown's heading-level prop (one copy) had the id of @lezer/highlight's style-rule prop
// (the other). test/scripts/lezerCommonOnce.test.ts keeps the copies at one.

import { forceParsing } from "@codemirror/language";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { beforeAll, describe, expect, it } from "vitest";
import { loadLanguage } from "../src/editor/languages";
import { editorTheme } from "../src/editor/theme";
import { stubLayout } from "./editorMount";

const MARKDOWN = [
  "# Title", "", "Some *emphasis*, **strong** and a [link](https://example.com).", "",
  "```ts", "const x = 1;", "```", "", "<div class=\"note\">html</div>", "", "## Second", "",
].join("\n");

beforeAll(stubLayout);

describe("Markdown in the editor", () => {
  it("is highlighted without crashing the highlighter", async () => {
    const crashes: unknown[] = [];
    const extensions = [editorTheme, await loadLanguage("markdown", "notes.md"), EditorView.exceptionSink.of((e) => crashes.push(e))];
    const view = new EditorView({ state: EditorState.create({ doc: MARKDOWN, extensions }), parent: document.body });
    forceParsing(view, MARKDOWN.length, 5000);
    /** The styled spans of the line starting with `start`: their texts. */
    const styledIn = (start: string): string[] => {
      const line = Array.from(view.contentDOM.querySelectorAll(".cm-line")).find((l) => l.textContent.startsWith(start));
      return Array.from(line?.querySelectorAll("span[class]") ?? [], (s) => s.textContent);
    };
    expect(crashes).toEqual([]);
    expect(styledIn("# Title").join("")).toBe("# Title");
    expect(styledIn("## Second").join("")).toBe("## Second");
    expect(styledIn("Some ")).toEqual(expect.arrayContaining(["*emphasis*", "**strong**"]));
    expect(styledIn("<div").length).toBeGreaterThan(0);
    view.destroy();
  });
});

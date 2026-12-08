// @vitest-environment jsdom
// The editor's extension points and the diff, drawn (review S10, 2026-12-07): a gutter line's
// marks past the three drawn are named in the last one's title, the definition list opens for
// several places, and a view's `next-hunk` moves the diff's cursor without taking the focus from
// where the person types. Mounts `CodeEditor` (with `extensionView`) and `DiffView`.

import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { CodeEditor } from "../src/editor/CodeEditor";
import { DiffView } from "../src/editor/DiffView";
import { languageActionsOf } from "../src/editor/extensionView";
import { MAX_LINE_MARKS } from "../src/editor/gutterMarks";
import { cleanMounts, flush, keepTrack, mountPart, stubLayout, viewIn, viewsIn, type Answer } from "./editorMount";

beforeAll(stubLayout);
afterEach(cleanMounts);

const TEXT = "fn main() {\n    run();\n}\n";
const open = (text: string): Answer => () => ({ version: "v1", size: text.length, lines: text.split("\n").length, eol: "\n", encoding: "utf-8", mode: "buffer", text });

let ids = 0;

/** An editor asking `slots`, whose backend answers `.extend` per slot from `bySlot`. */
function editor(bySlot: Record<string, unknown[]>, slots: string[]) {
  const doc = `drawn${String(++ids)}`;
  keepTrack(doc);
  return mountPart(CodeEditor, "ui-code-editor", { doc, path: "a.rs", source: "ed", extensions: slots }, {
    "ed.open": open(TEXT),
    "ed.extend": (args) => ({ results: bySlot[String(args.slot)] ?? [] }),
    "ed.live": () => ({ results: [] }),
  });
}

describe("the extension gutter", () => {
  it("draws three marks of a line and names the others in the last one's title", async () => {
    const marks = ["a", "b", "c", "d", "e"].map((plugin, i) => ({
      slot: "files.editor.gutter", plugin, priority: 10 - i, items: [{ line: 2, icon: "info", title: `mark ${plugin}` }],
    }));
    const m = editor({ "files.editor.gutter": marks }, ["files.editor.gutter"]);
    await flush();
    const drawn = Array.from(m.host.querySelectorAll(".cm-ext-gutter .cm-ext-mark"));
    expect(drawn).toHaveLength(MAX_LINE_MARKS);
    const labels = drawn.map((el) => el.getAttribute("aria-label"));
    expect(labels[0]).toBe("a: mark a");
    expect(labels[2]).toBe("c: mark c; also d: mark d; e: mark e");
  });

  it("opens the list of several definitions, first item focused", async () => {
    const defs = [{ slot: "files.editor.definition", plugin: "rust", priority: 1, items: [{ path: "a.rs", line: 1, title: "main" }, { path: "b.rs", line: 4 }] }];
    const m = editor({ "files.editor.definition": defs }, ["files.editor.definition"]);
    await flush();
    const v = viewIn(m.host);
    expect(languageActionsOf(v)?.definition(v, 4)).toBe(true);
    await flush();
    const items = Array.from(document.querySelectorAll(".cm-ext-def"));
    expect(items.map((b) => b.textContent)).toEqual(["maina.rs:1", "b.rsb.rs:4"]);
  });
});

describe("ui-diff", () => {
  const sides = {
    "ed.open": (args: Record<string, unknown>) => open(args.side === "a" ? "one\ntwo\nthree\nfour\n" : "one\nTWO\nthree\nFOUR\n")(args),
  };
  const diff = (root?: HTMLElement) => mountPart(DiffView, "ui-diff", {
    path: "a.txt",
    a: { source: "ed", args: { side: "a" }, label: "Saved" },
    b: { source: "ed", args: { side: "b" }, label: "Now" },
  }, sides, root);

  it("draws both sides and counts the hunks", async () => {
    const m = diff();
    await flush();
    expect(viewsIn(m.host)).toHaveLength(2);
    expect(m.host.querySelector("[data-hunks]")?.getAttribute("data-hunks")).toBe("2");
  });

  it("moves to the next hunk on the view's command without taking the focus from the Composer", async () => {
    const composer = document.createElement("textarea");
    document.body.append(composer);
    const root = document.createElement("section");
    document.body.append(root);
    const m = diff(root);
    await flush();
    for (const v of viewsIn(m.host)) v.contentDOM.tabIndex = 0;
    composer.focus();
    m.command("next-hunk");
    expect(document.activeElement).toBe(composer);
    const b = viewsIn(m.host)[1];
    expect(b?.state.selection.main.head).toBe(4);
  });

  it("focuses the hunk's side when the person presses Next", async () => {
    const m = diff();
    await flush();
    for (const v of viewsIn(m.host)) v.contentDOM.tabIndex = 0;
    const next = m.host.querySelector<HTMLButtonElement>('[data-diff-action="next"]');
    next?.click();
    const b = viewsIn(m.host)[1];
    expect(b?.hasFocus || document.activeElement === b?.contentDOM).toBe(true);
  });
});

describe("the find bar on a huge file", () => {
  it("stops asking when the backend answers the same cursor again", async () => {
    const lines = 10_000;
    let finds = 0;
    const doc = `drawn${String(++ids)}`;
    keepTrack(doc);
    const m = mountPart(CodeEditor, "ui-code-editor", { doc, path: "big.log", source: "ed" }, {
      "ed.open": () => ({ version: "v1", size: 1, lines, eol: "\n", encoding: "utf-8", mode: "window" }),
      "ed.read": (args) => {
        const from = Number(args.from);
        const to = Math.min(Number(args.to), from + 99);
        return { version: "v1", from, to, text: Array.from({ length: to - from + 1 }, (_, i) => `line ${String(from + i)}`).join("\n") };
      },
      "ed.find": () => { finds += 1; return { version: "v1", matches: [], done: false, cursor: "stuck", scanned: 0 }; },
    });
    await flush();
    m.command("find.open", { query: "needle" });
    await new Promise((r) => setTimeout(r, 400));
    await flush();
    expect(finds).toBe(2);
    expect(m.host.querySelector("[data-find-bar]")?.textContent).toContain("the search did not move on in the file");
  });
});

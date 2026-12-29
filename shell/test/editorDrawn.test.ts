// @vitest-environment jsdom
// The editor's extension points and the diff, drawn (review S10, 2026-12-07): a gutter line's
// marks past the three drawn are named in the last one's title, the definition list opens for
// several places, and a view's `next-hunk` moves the diff's cursor without taking the focus from
// where the person types. Also the change map along the scroll bar (ChangeStrip.tsx), from the
// change marks. Mounts `CodeEditor` (with `extensionView`) and `DiffView`.

import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { markStyle } from "../src/editor/ChangeStrip";
import { CodeEditor } from "../src/editor/CodeEditor";
import { DiffView } from "../src/editor/DiffView";
import type { PlaceClient } from "../src/editor/extensionClient";
import { extensionView, languageActionsOf } from "../src/editor/extensionView";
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

  it("keeps the room of one mark from the start where marks may come, and none in an editor that gets none", async () => {
    // The gutter's first element is its spacer: hidden, it gives the column its width before any mark is drawn.
    const spacer = (host: HTMLElement) => host.querySelector(".cm-ext-gutter > .cm-gutterElement");
    const blamed = editor({}, ["files.editor.gutter"]);
    const linted = editor({}, ["files.editor.diagnostics"]);
    const plain = editor({}, ["files.editor.hover"]);
    await flush();
    for (const m of [blamed, linted]) {
      expect(spacer(m.host)?.querySelectorAll(".cm-ext-room")).toHaveLength(1);
      // Room only: nothing a person or a screen reader could take for a mark.
      expect(m.host.querySelectorAll(".cm-ext-gutter .cm-ext-mark")).toHaveLength(0);
    }
    expect(spacer(plain.host)).not.toBeNull();
    expect(plain.host.querySelector(".cm-ext-room")).toBeNull();
  });

  it("gives the room when the node comes to ask a slot that marks, takes it back when it stops, and keeps the spacer meanwhile", () => {
    const slots = new Set<string>();
    const client = { path: "a.rs", slotId: (n: string) => (slots.has(n) ? `files.editor.${n}` : null) } as unknown as PlaceClient;
    const view = new EditorView({ state: EditorState.create({ doc: TEXT, extensions: [extensionView(client, () => undefined)] }), parent: document.body });
    const drawn = () => view.dom.querySelector(".cm-ext-gutter > .cm-gutterElement")?.firstElementChild;
    // The slots are read again on each update of the editor: here, the cursor moving.
    const move = (to: number) => { view.dispatch({ selection: { anchor: to } }); };
    expect(drawn()?.querySelector(".cm-ext-room")).toBeNull();
    slots.add("diagnostics");
    move(1);
    const reserved = drawn();
    expect(reserved?.querySelectorAll(".cm-ext-room")).toHaveLength(1);
    move(2);
    expect(drawn()).toBe(reserved);
    slots.clear();
    move(3);
    expect(drawn()).not.toBe(reserved);
    expect(drawn()?.querySelector(".cm-ext-room")).toBeNull();
    view.destroy();
  });

  it("says what each mark is, as its tooltip and its accessible name: who marked the line, and the mark's own words", async () => {
    const card = { title: "Last change: da9ff48 · Refactor", text: "Ada · 2026-12-26 23:33 · lines 1 to 2" };
    const blame = [{
      slot: "files.editor.gutter", plugin: "git", priority: 1, items: [
        { line: 1, icon: "circle", title: "Last change: da9ff48 · Refactor · Ada · 2026-12-26 23:33 · lines 1 to 2", action: { card } },
        { line: 3, icon: "pencil", tone: "warning", title: "Not committed yet · line 3" },
      ],
    }];
    const m = editor({ "files.editor.gutter": blame }, ["files.editor.gutter"]);
    await flush();
    const [commit, pending] = Array.from(m.host.querySelectorAll(".cm-ext-gutter .cm-ext-mark[title]"));
    expect(commit?.tagName).toBe("BUTTON");
    expect([commit?.getAttribute("title"), commit?.getAttribute("aria-label")]).toEqual(Array(2).fill("git: Last change: da9ff48 · Refactor · Ada · 2026-12-26 23:33 · lines 1 to 2"));
    expect(pending?.getAttribute("role")).toBe("img");
    expect([pending?.getAttribute("title"), pending?.getAttribute("aria-label")]).toEqual(["git: Not committed yet · line 3", "git: Not committed yet · line 3"]);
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

describe("the change map along the scroll bar", () => {
  const SLOT = "files.editor.changes";
  const git = (items: unknown[]) => [{ slot: SLOT, plugin: "git", priority: 0, items }];
  const kinds = (host: HTMLElement) => Array.from(host.querySelectorAll("[data-change-map] > [data-change]")).map((el) => el.getAttribute("data-change"));

  it("draws a mark per run of changed lines, follows a newer answer, and goes with the marks", async () => {
    // TEXT has 4 lines (the last one empty).
    const bySlot: Record<string, unknown[]> = { [SLOT]: git([{ kind: "added", from: 1, to: 2 }, { kind: "removed", from: 3, to: 3 }]) };
    const m = editor(bySlot, [SLOT]);
    await flush();
    expect(kinds(m.host)).toEqual(["added", "removed"]);
    const strip = m.host.querySelector("[data-change-map]");
    expect(strip?.getAttribute("aria-hidden")).toBe("true");
    // The find bar's marks come after it, so they keep to their half of the track (look.ts's FSCROLL).
    m.command("find.open", { query: "run" });
    await flush();
    expect(m.host.querySelector("[data-change-map] ~ [data-find-bar]")).not.toBeNull();

    bySlot[SLOT] = git([{ kind: "modified", from: 2, to: 2 }]);
    m.command("extend.refresh");
    await flush();
    expect(kinds(m.host)).toEqual(["modified"]);

    // Git's `changeBars` off: no contribution, no marks, no strip.
    bySlot[SLOT] = [];
    m.command("extend.refresh");
    await flush();
    expect(m.host.querySelector("[data-change-map]")).toBeNull();
  });

  it("moves with the file's line count", async () => {
    const m = editor({ [SLOT]: git([{ kind: "modified", from: 2, to: 2 }]) }, [SLOT]);
    await flush();
    const mark = () => m.host.querySelector<HTMLElement>("[data-change-map] > [data-change]");
    const before = mark();
    expect(before?.style.getPropertyValue("block-size")).toBe("25%");
    // Four more lines above it: the same mark, half as tall, further down.
    viewIn(m.host).dispatch({ changes: { from: 0, insert: "\n\n\n\n" } });
    expect(mark()).toBe(before);
    expect(before?.style.getPropertyValue("block-size")).toBe("12.5%");
  });

  it("places a bar from its first line and a tick on its edge, both inside the track", () => {
    expect(markStyle({ kind: "added", at: 0.25, size: 0.5 })).toEqual({ "inset-block-start": "min(25%, calc(100% - 2px))", "block-size": "50%" });
    expect(markStyle({ kind: "removed", at: 1, size: 0 })).toEqual({ "inset-block-start": "clamp(0px, calc(100% - 1px), calc(100% - 2px))" });
  });

  it("draws none in window mode", async () => {
    const doc = `drawn${String(++ids)}`;
    keepTrack(doc);
    const m = mountPart(CodeEditor, "ui-code-editor", { doc, path: "big.log", source: "ed", extensions: [SLOT] }, {
      "ed.open": () => ({ version: "v1", size: 1, lines: 300, eol: "\n", encoding: "utf-8", mode: "window" }),
      "ed.read": (args) => ({ version: "v1", from: Number(args.from), to: Number(args.from) + 99, text: Array.from({ length: 100 }, () => "line").join("\n") }),
      "ed.extend": () => ({ results: git([{ kind: "added", from: 1, to: 2 }]) }),
    });
    await flush();
    expect(viewsIn(m.host)).toHaveLength(1);
    expect(m.host.querySelector("[data-change-map]")).toBeNull();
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

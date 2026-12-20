// @vitest-environment jsdom
// The IDE layer in `ui-diff` (the shared code surface, codeSurface.ts): side b, when it shows the
// working-tree file, asks Files' backend (`editor.version`, `editor.extend`) whoever placed the diff,
// draws the contributors' marks, and finds definitions and references as the editor does (the
// events `navigate` and `references`); a side showing another revision has none; a side that is a
// followed document uses the document's own client and marks.

import type { EditorView } from "@codemirror/view";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { CodeEditor } from "../src/editor/CodeEditor";
import { DiffView } from "../src/editor/DiffView";
import { languageActionsOf } from "../src/editor/extensionView";
import { loadLanguage } from "../src/editor/languages";
import { cleanMounts, flush, keepTrack, mountPart, stubLayout, viewsIn, type Answer, type Mounted } from "./editorMount";

const filesCalls = vi.hoisted((): { workspace: string; plugin: string; handler: string; args: Record<string, unknown> }[] => []);
const filesAnswers = vi.hoisted((): { current: Record<string, (args: Record<string, unknown>) => unknown> } => ({ current: {} }));

vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  callPlugin: (workspace: string, plugin: string, handler: string, args: Record<string, unknown>) => {
    filesCalls.push({ workspace, plugin, handler, args });
    const answer = filesAnswers.current[handler];
    return answer ? Promise.resolve(answer(args)) : Promise.reject(new Error(`no ${handler}`));
  },
}));

beforeAll(async () => {
  stubLayout();
  // The diff draws its views (and side b asks Files) only once the path's language pack is
  // imported: the file's first import of it takes as long as the machine is busy.
  await loadLanguage("rust", "src/a.rs");
});
beforeEach(() => {
  filesCalls.length = 0;
  filesAnswers.current = {};
});
afterEach(cleanMounts);

const A = "one\ntwo\nthree\nfour\n";
const B = "one\nTWO\nthree\nFOUR\n";
const open = (text: string): Answer => () => ({ version: "v1", size: text.length, lines: text.split("\n").length, eol: "\n", encoding: "utf-8", mode: "buffer", text });

const SLOTS = ["files.editor.definition", "files.editor.references", "files.editor.diagnostics"];
const DIAGNOSTIC = { from: { line: 2, col: 0 }, to: { line: 2, col: 3 }, severity: "error", message: "no" };

/** What Files' backend answers: the version, then each slot's items. */
function files(bySlot: Record<string, unknown[]>): void {
  filesAnswers.current = {
    "editor.version": () => ({ version: "disk1" }),
    "editor.extend": (args) => ({ results: [{ slot: String(args.slot), plugin: "rust", contribution: "x", priority: 1, items: bySlot[String(args.slot)] ?? [] }] }),
  };
}

const sources = { "side.open": (args: Record<string, unknown>) => open(args.ref === "head" ? A : B)(args) };

const diff = (b: Record<string, unknown>) => mountPart(DiffView, "ui-diff", {
  path: "src/a.rs",
  a: { source: "side", args: { ref: "head" }, label: "HEAD" },
  b: { source: "side", args: { ref: "worktree" }, label: "Working copy", ...b },
}, sources);

/** The diff builds its editors once the file's language is imported, which can take a while under load. */
const LOADED = { timeout: 5000 };

/** Waits until `check` passes: the two editors built, a mark drawn, an event sent. */
const until = <T>(check: () => T): Promise<T> => vi.waitFor(check, LOADED);

/** The diff's two views once drawn, after what their drawing started has run. */
async function drawn(m: Mounted): Promise<EditorView[]> {
  await until(() => { expect(viewsIn(m.host)).toHaveLength(2); });
  await flush();
  return viewsIn(m.host);
}

describe("ui-diff's IDE layer on the working copy", () => {
  it("asks Files' backend, not the placing plugin's, and draws the marks on side b only", async () => {
    files({ "files.editor.diagnostics": [DIAGNOSTIC] });
    const m = diff({ extensions: SLOTS, file: "src/a.rs" });
    const [a, b] = await drawn(m);
    await until(() => { expect(b?.dom.querySelectorAll(".cm-ext-diag")).toHaveLength(1); });
    expect(filesCalls.every((c) => c.plugin === "files" && c.workspace === "w")).toBe(true);
    expect(filesCalls.filter((c) => c.handler === "editor.version")[0]?.args).toEqual({ path: "src/a.rs" });
    expect(filesCalls.filter((c) => c.handler === "editor.extend").map((c) => c.args.slot)).toEqual(["files.editor.diagnostics"]);
    expect(filesCalls.find((c) => c.handler === "editor.extend")?.args).toMatchObject({ path: "src/a.rs", version: "disk1", dirty: false });
    expect(a?.dom.querySelector(".cm-ext-diag")).toBeNull();
    expect(a ? languageActionsOf(a) : null).toBeNull();
    expect(b ? languageActionsOf(b)?.offers("definition") : null).toBe(true);
  });

  it("tells the view the place a definition is at (navigate), and the references found", async () => {
    files({
      "files.editor.definition": [{ path: "src/lib.rs", line: 7, col: 4 }],
      "files.editor.references": [{ path: "src/a.rs", line: 2, col: 0, text: "TWO" }, { path: "src/b.rs", line: 9 }],
    });
    const m = diff({ extensions: SLOTS, file: "src/a.rs" });
    const b = (await drawn(m))[1];
    if (!b) throw new Error("no side b");
    const actions = await until(() => {
      const found = languageActionsOf(b);
      expect(found).not.toBeNull();
      return found;
    });
    expect(actions?.definition(b, 5)).toBe(true);
    expect(actions?.references(b, 5)).toBe(true);
    await until(() => { expect(m.events.map(([n]) => n)).toEqual(expect.arrayContaining(["navigate", "references"])); });
    expect(m.events.find(([n]) => n === "navigate")?.[1]).toEqual({ path: "src/lib.rs", line: 7, col: 4 });
    const found = m.events.find(([n]) => n === "references")?.[1] as { path: string; line: number; items: { path: string; line: number }[] };
    expect(found).toMatchObject({ path: "src/a.rs", line: 2, items: [{ path: "src/a.rs", line: 2 }, { path: "src/b.rs", line: 9 }] });
  });

  it("gives a side with no `file` or no `extensions` the language only, and calls nothing", async () => {
    files({});
    for (const b of [{ extensions: SLOTS }, { file: "src/a.rs" }, {}]) {
      const views = await drawn(diff(b));
      for (const v of views) expect(languageActionsOf(v)).toBeNull();
    }
    expect(filesCalls).toEqual([]);
  });

  it("tells a failing Files backend once, as the diff's error", async () => {
    filesAnswers.current = { "editor.version": () => { throw new Error("files is down"); } };
    const m = diff({ extensions: SLOTS, file: "src/a.rs" });
    await drawn(m);
    await until(() => { expect(m.events.some(([n]) => n === "error")).toBe(true); });
    await flush();
    expect(m.events.filter(([n]) => n === "error")).toHaveLength(1);
    expect(viewsIn(m.host)).toHaveLength(2);
  });
});

describe("ui-diff's IDE layer on a followed document", () => {
  it("shows the marks of the document's own client on side b", async () => {
    const doc = "diffide-doc";
    keepTrack(doc);
    const editor = mountPart(CodeEditor, "ui-code-editor", { doc, path: "a.rs", source: "ed", extensions: ["files.editor.diagnostics"] }, {
      "ed.open": open(B),
      "ed.extend": (args) => ({ results: [{ slot: String(args.slot), plugin: "rust", contribution: "x", priority: 1, items: [DIAGNOSTIC] }] }),
      "ed.live": () => ({ results: [] }),
    });
    await until(() => { expect(editor.host.querySelectorAll(".cm-ext-diag")).toHaveLength(1); });
    const m = mountPart(DiffView, "ui-diff", { path: "a.rs", a: { source: "side", args: { ref: "head" }, label: "HEAD" }, b: { doc, label: "Yours" } }, sources);
    const [a, b] = await drawn(m);
    await until(() => { expect(b?.dom.querySelectorAll(".cm-ext-diag")).toHaveLength(1); });
    expect(a?.dom.querySelector(".cm-ext-diag")).toBeNull();
    expect(b ? languageActionsOf(b) : null).not.toBeNull();
    expect(filesCalls).toEqual([]);
  });
});

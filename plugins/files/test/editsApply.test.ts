// Edits to other files from a rename or a code action (the editor's `edits` event): reading the
// event, the changes the editor's `apply` takes, the inverse edits of the toast's Undo, and the run:
// which file goes to the editor, which to disk, which is refused, and what the toast says.

import type { FileEdit } from "@papote/plugin";
import type { ElementNode } from "@papote/plugin/view";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { EditsRun, type EditsHost } from "../views/editsApply.ts";
import { inverseOf, readEdits, textChangesOf } from "../views/editsModel.ts";
import { strings } from "../views/strings.ts";

const toasts: { text: string; options: { id?: string; tone?: string; action?: { label: string; run: () => void } } }[] = [];
vi.mock("@papote/plugin/view", async (original) => ({
  ...(await original<typeof import("@papote/plugin/view")>()),
  toast: (text: string, options: object = {}) => { toasts.push({ text, options }); },
}));

const at = (line: number, col: number) => ({ line, col });
const change = (line: number, from: number, to: number, insert: string) => ({ from: at(line, from), to: at(line, to), insert });
const edit = (path: string, ...changes: ReturnType<typeof change>[]): FileEdit => ({ path, changes });

describe("reading the event", () => {
  it("reads label, edits, partial and here, and puts a file named twice together", () => {
    expect(readEdits({ label: "Renamed", partial: true, here: true, edits: [edit("a.ts", change(1, 0, 1, "x")), edit("a.ts", change(2, 0, 1, "y")), edit("b.ts")] })).toEqual({
      label: "Renamed",
      partial: true,
      here: true,
      edits: [edit("a.ts", change(1, 0, 1, "x"), change(2, 0, 1, "y"))],
    });
    expect(readEdits({ label: "x", edits: [] })).toEqual({ label: "x", edits: [], partial: false, here: false });
  });

  it("is null for anything else, or any malformed edit", () => {
    for (const bad of [null, "x", {}, { label: "x" }, { label: 1, edits: [] }, { label: "x", edits: [{ path: "", changes: [] }] }, { label: "x", edits: [{ path: "a", changes: [{ from: at(0, 0), to: at(1, 0), insert: "" }] }] }, { label: "x", edits: [{ path: "a", changes: [{ from: at(1, 0), to: at(1, 0) }] }] }]) {
      expect(readEdits(bad)).toBeNull();
    }
  });
});

describe("text changes and their inverse", () => {
  const TEXT = "let foo = 1;\nuse(foo);\nend";

  it("turns lines and columns into offsets, sorted, with line breaks counted once", () => {
    expect(textChangesOf(TEXT, edit("a.ts", change(2, 4, 7, "bar"), change(1, 4, 7, "bar")))).toEqual([{ from: 4, to: 7, insert: "bar" }, { from: 17, to: 20, insert: "bar" }]);
    expect(textChangesOf("a\r\nb", edit("a.ts", change(2, 0, 1, "c")))).toEqual([{ from: 2, to: 3, insert: "c" }]);
  });

  it("is null for a place off the text, a column past the line, or overlapping changes", () => {
    expect(textChangesOf(TEXT, edit("a.ts", change(9, 0, 9, "x")))).toBeNull();
    expect(textChangesOf(TEXT, edit("a.ts", change(1, 0, 40, "x")))).toBeNull();
    expect(textChangesOf(TEXT, edit("a.ts", change(1, 0, 5, "x"), change(1, 3, 6, "y")))).toBeNull();
  });

  /** The text after `edit`, by the offsets `textChangesOf` gives. */
  function applied(text: string, e: FileEdit): string {
    const changes = textChangesOf(text, e);
    if (!changes) throw new Error("does not fit");
    return [...changes].reverse().reduce((t, c) => t.slice(0, c.from) + c.insert + t.slice(c.to), text.replace(/\r\n?/g, "\n"));
  }

  it("puts a file back as it was, whatever the edit adds or removes", () => {
    const edits = [
      edit("a.ts", change(1, 4, 7, "renamed"), change(2, 4, 7, "renamed")),
      edit("a.ts", change(1, 0, 0, "// head\nsecond\n"), change(3, 0, 3, "")),
      edit("a.ts", change(1, 12, 12, "\n"), change(2, 0, 0, "x")),
    ];
    for (const e of edits) {
      const inverse = inverseOf(TEXT, e);
      expect(inverse).not.toBeNull();
      if (!inverse) continue;
      expect(applied(applied(TEXT, e), inverse)).toBe(TEXT);
    }
  });

  it("is null when the edit does not fit the original", () => {
    expect(inverseOf(TEXT, edit("a.ts", change(9, 0, 9, "x")))).toBeNull();
  });
});

describe("the run", () => {
  const s = strings("en");

  interface Setup {
    host: EditsHost;
    disk: Map<string, string>;
    writes: { edits: FileEdit[]; versions?: Record<string, string> }[];
    applies: { base: string; changes: unknown; label: string }[];
    run: EditsRun;
  }

  function setup(options: { shown?: string; dirty?: string[]; failWrite?: Record<string, string>; unreadable?: string[] } = {}): Setup {
    const disk = new Map([["b.ts", "let foo = 1;\nuse(foo);"], ["c.ts", "foo()"], ["shown.ts", "foo\nbar"]]);
    const writes: Setup["writes"] = [];
    const applies: Setup["applies"] = [];
    const editor = {} as ElementNode<"ui-code-editor">;
    const host: EditsHost = {
      strings: () => s,
      editorOf: (path) => (path === options.shown ? editor : null),
      dirty: (path) => (options.dirty ?? []).includes(path),
      baseOf: () => "v-base",
      read: (path) => (options.unreadable?.includes(path) || !disk.has(path) ? Promise.reject(new Error("is binary")) : Promise.resolve(disk.get(path) ?? "")),
      applyEdits: (edits, versions) => {
        writes.push({ edits, ...(versions ? { versions } : {}) });
        const written: { path: string; version: string }[] = [];
        const failed: { path: string; code: string; message: string }[] = [];
        for (const e of edits) {
          const why = options.failWrite?.[e.path];
          if (why) failed.push({ path: e.path, code: "changed", message: why });
          else written.push({ path: e.path, version: `w-${e.path}` });
        }
        return Promise.resolve({ written, failed });
      },
      apply: (_editor, base, changes, label) => { applies.push({ base, changes, label }); },
    };
    return { host, disk, writes, applies, run: new EditsRun(host) };
  }

  const event = (...edits: FileEdit[]) => ({ label: "Renamed to \"bar\"", edits, partial: false, here: true });

  beforeEach(() => { toasts.length = 0; });

  it("writes the other files on disk, says how many files with the shown one, and offers Undo", async () => {
    const { run, writes } = setup();
    const out = await run.handle(event(edit("b.ts", change(1, 4, 7, "bar")), edit("c.ts", change(1, 0, 3, "bar"))));
    expect(writes).toHaveLength(1);
    expect(writes[0]?.versions).toBeUndefined();
    expect(out.written.map((w) => w.path)).toEqual(["b.ts", "c.ts"]);
    expect(toasts.at(-1)?.text).toBe("Renamed to \"bar\" in 3 files.");
    expect(toasts.at(-1)?.options.action?.label).toBe("Undo");
    expect(toasts.at(-1)?.options.tone).toBeUndefined();
  });

  it("Undo writes the inverse edits through the same path, guarded by the versions written", async () => {
    const { run, writes } = setup();
    await run.handle(event(edit("b.ts", change(1, 4, 7, "bar"), change(2, 4, 7, "bar"))));
    toasts.at(-1)?.options.action?.run();
    await vi.waitFor(() => { expect(writes).toHaveLength(2); });
    expect(writes[1]?.versions).toEqual({ "b.ts": "w-b.ts" });
    expect(writes[1]?.edits).toEqual([edit("b.ts", change(1, 4, 7, "foo"), change(2, 4, 7, "foo"))]);
    await vi.waitFor(() => { expect(toasts.at(-1)?.text).toBe("Undone in 1 file."); });
  });

  it("names a failure, offers no Undo, and still writes the others", async () => {
    const { run } = setup({ failWrite: { "c.ts": "c.ts changed since the edits were worked out" } });
    const out = await run.handle(event(edit("b.ts", change(1, 4, 7, "bar")), edit("c.ts", change(1, 0, 3, "bar"))));
    expect(out.written.map((w) => w.path)).toEqual(["b.ts"]);
    expect(out.undo).toBeNull();
    expect(toasts.at(-1)?.text).toBe("Renamed to \"bar\" in 2 files. Not changed: c.ts: c.ts changed since the edits were worked out.");
    expect(toasts.at(-1)?.options).toMatchObject({ tone: "warning" });
    expect(toasts.at(-1)?.options.action).toBeUndefined();
  });

  it("says a file that cannot be read, and writes the rest", async () => {
    const { run, writes } = setup({ unreadable: ["c.ts"] });
    await run.handle(event(edit("b.ts", change(1, 4, 7, "bar")), edit("c.ts", change(1, 0, 3, "bar"))));
    expect(writes[0]?.edits.map((e) => e.path)).toEqual(["b.ts"]);
    expect(toasts.at(-1)?.text).toContain("Not changed: c.ts: is binary.");
  });

  it("sends the shown file's editor the apply command against its base, and offers no Undo", async () => {
    const { run, applies, writes } = setup({ shown: "shown.ts" });
    const out = await run.handle(event(edit("shown.ts", change(1, 0, 3, "bar")), edit("b.ts", change(1, 4, 7, "bar"))));
    expect(applies).toEqual([{ base: "v-base", changes: [{ from: 0, to: 3, insert: "bar" }], label: "Renamed to \"bar\"" }]);
    expect(writes[0]?.edits.map((e) => e.path)).toEqual(["b.ts"]);
    expect(out.applied).toEqual(["shown.ts"]);
    expect(out.undo).toBeNull();
    expect(toasts.at(-1)?.text).toBe("Renamed to \"bar\" in 3 files.");
  });

  it("leaves a file with unsaved edits alone and says so", async () => {
    const { run, writes, applies } = setup({ dirty: ["b.ts"], shown: "shown.ts" });
    await run.handle(event(edit("b.ts", change(1, 4, 7, "bar")), edit("shown.ts", change(1, 0, 3, "bar"))));
    expect(writes).toEqual([]);
    expect(applies).toHaveLength(1);
    expect(toasts.at(-1)?.text).toContain("Not changed: b.ts: it has unsaved edits: save or close it, then try again.");
  });

  it("does not apply edits that do not fit the shown file's text", async () => {
    const { run, applies } = setup({ shown: "shown.ts" });
    await run.handle(event(edit("shown.ts", change(9, 0, 9, "bar"))));
    expect(applies).toEqual([]);
    expect(toasts.at(-1)?.text).toContain("shown.ts: the edits do not fit its text");
  });

  it("says `partial`, even with no other file", async () => {
    const { run, writes } = setup();
    await run.handle({ label: "Renamed to \"bar\"", edits: [], partial: true, here: true });
    expect(writes).toEqual([]);
    expect(toasts.at(-1)?.text).toBe("Renamed to \"bar\" in 1 file. Some changes were left out (such as renaming files).");
    expect(toasts.at(-1)?.options.tone).toBe("warning");
  });

  it("uses the action's title as the label", async () => {
    const { run } = setup();
    await run.handle({ label: "Add missing import", edits: [edit("b.ts", change(1, 0, 0, "import x;\n"))], partial: false, here: false });
    expect(toasts.at(-1)?.text).toBe("Add missing import in 1 file.");
  });

  it("says when the backend failed as a whole", async () => {
    const { run, host } = setup();
    host.applyEdits = () => Promise.reject(new Error("backend is gone"));
    const out = await run.handle(event(edit("b.ts", change(1, 4, 7, "bar"))));
    expect(out.failed).toEqual([{ path: "b.ts", message: "backend is gone" }]);
    expect(toasts.at(-1)?.text).toContain("Not changed: b.ts: backend is gone.");
  });

  it("says when an Undo is refused", async () => {
    const { run, host } = setup();
    await run.handle(event(edit("b.ts", change(1, 4, 7, "bar"))));
    host.applyEdits = () => Promise.resolve({ written: [], failed: [{ path: "b.ts", code: "changed", message: "changed since" }] });
    toasts.at(-1)?.options.action?.run();
    await vi.waitFor(() => { expect(toasts.at(-1)?.text).toBe("Could not undo: b.ts: changed since."); });
  });
});

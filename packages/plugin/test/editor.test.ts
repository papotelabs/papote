import { describe, expect, expectTypeOf, it } from "vitest";
import { CODE_EDITOR_COMMANDS, COMPONENTS, DIFF_COMMANDS, EDITOR_PLACED_SLOTS, EDITOR_PUSHED_SLOTS, EDITOR_SLOT_NAMES, SYMBOL_KINDS, type EditorExtendParams, type EditorOpenResult, type EditorOptions, type EditorReadOnlyReason, type EditorReadResult, type FileEdit, type HighlightItem, type LineCol, type SymbolItem, type SymbolKind, type WorkspaceSymbol } from "../src/index";
import type { DiffProps } from "../src/diff";
import type { WorkerMessage } from "../src/protocol";
import { createView, type Port } from "../src/view/view";

/** A fake worker scope that records what the view posts. */
function fakePort() {
  const posted: WorkerMessage[] = [];
  const port: Port = {
    postMessage: (message) => { posted.push(message); },
    addEventListener: () => undefined,
  };
  return { port, posted };
}

describe("commands to a code editor", () => {
  it("posts a command with the node id, the name and a copy of the arguments", () => {
    const { port, posted } = fakePort();
    const v = createView(port);
    const editor = v.el("ui-code-editor", { doc: "a.rs", path: "src/a.rs", source: "editor" }, [], { saved: () => undefined });
    const args = { line: 3, ring: true };
    v.command(editor, "reveal", args);
    v.command(editor, "save.run");
    expect(posted).toEqual([
      { t: "command", node: editor.id, name: "reveal", args: { line: 3, ring: true } },
      { t: "command", node: editor.id, name: "save.run", args: {} },
    ]);
    expect((posted[0] as { args: unknown }).args).not.toBe(args);
  });

  it("sends select without taking the focus unless the view asks for it", () => {
    const { port, posted } = fakePort();
    const v = createView(port);
    const editor = v.el("ui-code-editor", { doc: "a.rs", path: "src/a.rs", source: "editor" });
    v.command(editor, "select", { anchor: { line: 2, col: 0 } });
    v.command(editor, "select", { anchor: { line: 2, col: 0 }, focus: true });
    v.command(editor, "focus");
    expect(posted).toEqual([
      { t: "command", node: editor.id, name: "select", args: { anchor: { line: 2, col: 0 }, focus: false } },
      { t: "command", node: editor.id, name: "select", args: { anchor: { line: 2, col: 0 }, focus: true } },
      { t: "command", node: editor.id, name: "focus", args: {} },
    ]);
  });

  it("types the place-keeping options of reveal and select", () => {
    const { port, posted } = fakePort();
    const v = createView(port);
    const editor = v.el("ui-code-editor", { doc: "a.rs", path: "src/a.rs", source: "editor" }, [], {
      scroll: (p) => { expectTypeOf(p).toEqualTypeOf<{ first: number; last: number; top: number }>(); },
    });
    v.command(editor, "reveal", { line: 120, align: "start", top: 6, cursor: false });
    v.command(editor, "select", { anchor: { line: 121, col: 0 }, focus: false, scroll: false });
    expect(posted.map((m) => (m as { args: unknown }).args)).toEqual([
      { line: 120, align: "start", top: 6, cursor: false },
      { anchor: { line: 121, col: 0 }, focus: false, scroll: false },
    ]);
  });
});

describe("a file with a line too long to hold whole", () => {
  it("types the cut line of a read, and the read-only reason of open and ready", () => {
    const part: EditorReadResult = { version: "v1", from: 2, to: 2, text: "start…", cut: 2 };
    expect(part.cut).toBe(2);
    expectTypeOf<EditorReadResult["cut"]>().toEqualTypeOf<number | undefined>();
    const opened: EditorOpenResult = { version: "v1", size: 3_000_000, lines: 3, eol: "\n", encoding: "utf-8", mode: "buffer", readOnly: true, readOnlyReason: "long-line" };
    expect("binary" in opened ? null : opened.readOnlyReason).toBe("long-line");
    expectTypeOf<EditorReadOnlyReason>().toEqualTypeOf<"long-line">();
    const { port } = fakePort();
    const v = createView(port);
    v.el("ui-code-editor", { doc: "a.rs", path: "src/a.rs", source: "editor" }, [], {
      ready: (p) => {
        expectTypeOf(p.readOnly).toEqualTypeOf<boolean | undefined>();
        expectTypeOf(p.readOnlyReason).toEqualTypeOf<EditorReadOnlyReason | undefined>();
      },
    });
  });
});

describe("E3: rebase, apply, proposals", () => {
  it("lists the commands and types their arguments and events", () => {
    expect(CODE_EDITOR_COMMANDS).toEqual(expect.arrayContaining(["apply", "rebase", "merge.undo", "conflict.keepMine", "conflict.takeTheirs", "proposal.show", "proposal.clear"]));
    const { port, posted } = fakePort();
    const v = createView(port);
    const editor = v.el("ui-code-editor", { doc: "a.rs", path: "src/a.rs", source: "editor" }, [], {
      proposal: (p) => { expectTypeOf(p.outcome).toEqualTypeOf<"accepted" | "rejected" | "stale">(); },
      merged: (p) => { expectTypeOf(p.lines).toEqualTypeOf<number[]>(); },
    });
    v.command(editor, "rebase");
    v.command(editor, "proposal.show", { id: "p1", base: "v1", label: "Edit by Assistant", changes: [{ from: 0, to: 1, insert: "x" }] });
    expect(posted.map((m) => (m as { name: string }).name)).toEqual(["rebase", "proposal.show"]);
  });
});

describe("rename and code actions", () => {
  it("adds the placed slots `rename` and `actions`, and `edits` to the editor's events", () => {
    expect(EDITOR_SLOT_NAMES).toEqual(expect.arrayContaining(["rename", "actions"]));
    expect(EDITOR_PLACED_SLOTS).toEqual(expect.arrayContaining(["rename", "actions"]));
    expect(EDITOR_PUSHED_SLOTS).not.toContain("rename");
    expect(COMPONENTS["ui-code-editor"].events).toContain("edits");
  });

  it("types the edits event and the slots' arguments", () => {
    const { port } = fakePort();
    const v = createView(port);
    v.el("ui-code-editor", { doc: "a.rs", path: "src/a.rs", source: "editor" }, [], {
      edits: (p) => {
        expectTypeOf(p.label).toEqualTypeOf<string>();
        expectTypeOf(p.edits).toEqualTypeOf<FileEdit[]>();
        expectTypeOf(p.partial).toEqualTypeOf<boolean | undefined>();
      },
    });
    expectTypeOf<EditorExtendParams["newName"]>().toEqualTypeOf<string | undefined>();
    expectTypeOf<EditorExtendParams["only"]>().toEqualTypeOf<"quickfix" | "refactor" | "source" | undefined>();
    expectTypeOf<EditorExtendParams["range"]>().toEqualTypeOf<{ from: LineCol; to: LineCol } | undefined>();
  });
});

describe("format, inlay hints and folding", () => {
  it("adds `inlayHints` and `folding` as pushed slots and `format` as a placed one", () => {
    expect(EDITOR_PUSHED_SLOTS).toEqual(expect.arrayContaining(["inlayHints", "folding"]));
    expect(EDITOR_PLACED_SLOTS).toContain("format");
    expect(EDITOR_PUSHED_SLOTS).not.toContain("format");
    expect(EDITOR_PLACED_SLOTS).not.toContain("folding");
    expect(EDITOR_SLOT_NAMES).toEqual(expect.arrayContaining(["format", "inlayHints", "folding"]));
  });

  it("types the format ask with its range and indentation, and the editor option", () => {
    const ask: EditorExtendParams = { path: "a.ts", version: "v", rev: 1, slot: "files.editor.format", dirty: false, range: { from: { line: 1, col: 0 }, to: { line: 2, col: 0 } }, options: { tabSize: 2, insertSpaces: true } };
    expect(ask.options?.insertSpaces).toBe(true);
    const options: EditorOptions = { inlayHints: false };
    expect(options.inlayHints).toBe(false);
  });

  it("gives the code editor the commands that format, rename and list actions", () => {
    expect(CODE_EDITOR_COMMANDS).toEqual(expect.arrayContaining(["format.run", "rename.run", "actions.run"]));
  });
});

describe("the symbols", () => {
  it("adds `symbols` as a pushed slot and `highlights` as a placed one, both editor slots", () => {
    expect(EDITOR_PUSHED_SLOTS).toContain("symbols");
    expect(EDITOR_PLACED_SLOTS).toContain("highlights");
    expect(EDITOR_PUSHED_SLOTS).not.toContain("highlights");
    expect(EDITOR_PLACED_SLOTS).not.toContain("symbols");
    expect(EDITOR_SLOT_NAMES).toEqual(expect.arrayContaining(["symbols", "highlights"]));
    expect(SYMBOL_KINDS).toHaveLength(26);
    expect(SYMBOL_KINDS).toEqual(expect.arrayContaining(["enumMember", "typeParameter", "class", "function"]));
  });

  it("gives the code editor the `symbols` and `history` events, typed", () => {
    expect(COMPONENTS["ui-code-editor"].events).toEqual(expect.arrayContaining(["symbols", "history"]));
    const { port } = fakePort();
    const v = createView(port);
    v.el("ui-code-editor", { doc: "a.rs", path: "src/a.rs", source: "editor" }, [], {
      symbols: (p) => {
        expectTypeOf(p.items).toEqualTypeOf<SymbolItem[]>();
        expectTypeOf(p.items[0]?.kind).toEqualTypeOf<SymbolKind | undefined>();
        expectTypeOf(p.items[0]?.selection).toEqualTypeOf<{ from: LineCol; to: LineCol } | undefined>();
      },
      history: (p) => { expectTypeOf(p.direction).toEqualTypeOf<"back" | "forward">(); },
    });
    expectTypeOf<HighlightItem["kind"]>().toEqualTypeOf<"text" | "read" | "write" | undefined>();
    expectTypeOf<WorkspaceSymbol["col"]>().toEqualTypeOf<number | undefined>();
  });
});

describe("ui-diff", () => {
  it("takes two sides, a layout and a mode; sends hunks, current, hunk, error and the IDE layer's navigate, references and action", () => {
    expect(COMPONENTS["ui-diff"]).toEqual({ props: ["path", "language", "layout", "a", "b", "mode", "whitespace", "wrap", "controls", "fill"], events: ["hunks", "current", "hunk", "error", "navigate", "references", "action", "edits"], children: false });
    expect(DIFF_COMMANDS).toEqual(["next-hunk", "previous-hunk", "use-all"]);
  });

  it("lets a view turn wrapping off, draw the controls itself from `current`, and fill its parent", () => {
    const { port } = fakePort();
    const v = createView(port);
    const diff = v.el("ui-diff", {
      path: "src/a.rs",
      a: { label: "HEAD", source: "side", args: { path: "src/a.rs", ref: "head" } },
      b: { label: "Working copy", source: "side", args: { path: "src/a.rs", ref: "worktree" } },
      wrap: false,
      controls: false,
      fill: true,
    }, [], {
      current: (p) => { expectTypeOf(p).toEqualTypeOf<{ index: number; count: number }>(); },
    });
    expect(diff.props).toMatchObject({ wrap: false, controls: false, fill: true });
    expectTypeOf<DiffProps["wrap"]>().toEqualTypeOf<boolean | undefined>();
  });

  it("gives the working-copy side the IDE layer: extensions and file, and the editor's navigate and references events", () => {
    const { port } = fakePort();
    const v = createView(port);
    const diff = v.el("ui-diff", {
      path: "src/a.rs",
      a: { label: "HEAD", source: "side", args: { path: "src/a.rs", ref: "head" } },
      b: { label: "Working copy", source: "side", args: { path: "src/a.rs", ref: "worktree" }, extensions: ["files.editor.hover", "files.editor.definition"], file: "src/a.rs" },
    }, [], {
      navigate: (p) => { expectTypeOf(p).toEqualTypeOf<{ path: string; line?: number; col?: number }>(); },
      references: (p) => { expectTypeOf(p.items[0]?.path).toEqualTypeOf<string | undefined>(); },
    });
    expect(diff.props.b).toMatchObject({ extensions: ["files.editor.hover", "files.editor.definition"], file: "src/a.rs" });
  });

  it("posts its commands to the node", () => {
    const { port, posted } = fakePort();
    const v = createView(port);
    const diff = v.el("ui-diff", {
      path: "src/a.rs",
      a: { label: "On disk", source: "editor", args: { path: "src/a.rs" } },
      b: { label: "Yours", doc: "src/a.rs" },
      mode: "resolve",
    }, [], {
      hunk: (p) => { expectTypeOf(p.action).toEqualTypeOf<"use-a" | "use-b">(); },
    });
    v.command(diff, "next-hunk");
    v.command(diff, "use-all", { side: "a" });
    expect(posted).toEqual([
      { t: "command", node: diff.id, name: "next-hunk", args: {} },
      { t: "command", node: diff.id, name: "use-all", args: { side: "a" } },
    ]);
  });
});

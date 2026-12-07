import { describe, expect, expectTypeOf, it } from "vitest";
import { CODE_EDITOR_COMMANDS, COMPONENTS, DIFF_COMMANDS } from "../src/index";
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

describe("ui-diff", () => {
  it("takes two sides, a layout and a mode; sends hunks, hunk and error", () => {
    expect(COMPONENTS["ui-diff"]).toEqual({ props: ["path", "language", "layout", "a", "b", "mode", "whitespace"], events: ["hunks", "hunk", "error"], children: false });
    expect(DIFF_COMMANDS).toEqual(["next-hunk", "previous-hunk", "use-all"]);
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

// Stage E3 of the code editor widget: `rebase` (wiki: Code editor widget, "Changes on disk:
// rebase"), `apply`, inline proposals, and the pure parts of `ui-diff` (its sides and the edits of
// Use a / Use b). The CodeMirror views themselves need a DOM; these drive the document store.

import { Chunk } from "@codemirror/merge";
import { ChangeSet, EditorState, Text } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import { EditorDocument, type Call } from "../src/editor/document";
import { chunkEdits, hunkAt } from "../src/editor/diffChunks";
import { checkSides, overLimit, readSide, sideOf, DIFF_MAX_CHARS } from "../src/editor/diffSides";
import { changedLinesAfter, changeSetOf, diffChanges, planRebase, spansMeet, touchedLines } from "../src/editor/merge";
import { proposalsOf } from "../src/editor/proposals";
import { loadDocument } from "../src/editor/session";
import { applyEdit, clearProposal, rebaseDocument, resolveConflict, saveSynced, settleProposal, showProposalOf, undoMerge } from "../src/editor/sync";

type Answers = Record<string, (args: Record<string, unknown>) => unknown>;

function backend(answers: Answers) {
  const calls: { handler: string; args: Record<string, unknown> }[] = [];
  const call: Call = (handler, args) => {
    calls.push({ handler, args });
    const answer = answers[handler];
    if (!answer) return Promise.reject(new Error(`no ${handler}`));
    try {
      return Promise.resolve(answer(args));
    } catch (error) {
      return Promise.reject(error instanceof Error ? error : new Error(String(error)));
    }
  };
  return { calls, call };
}

const open = (text: string, version = "v1") => ({ version, size: text.length, lines: text.split("\n").length, eol: "\n", encoding: "utf-8", mode: "buffer", text });

/** A document loaded from `disk`, whose `.open` answers what `disk.text` holds then. */
async function loaded(text: string, answers: Answers = {}) {
  const disk = { text, version: "v1" };
  const b = backend({ "ed.open": () => open(disk.text, disk.version), ...answers });
  const doc = new EditorDocument("k", "a.rs", "ed", b.call);
  const events: [string, unknown][] = [];
  doc.emit = (name, payload) => { events.push([name, payload]); };
  await loadDocument(doc);
  return { doc, events, calls: b.calls, disk };
}

const textOf = (doc: EditorDocument) => doc.state?.doc.toString();
const type = (doc: EditorDocument, from: number, to: number, insert: string) => { doc.apply({ changes: { from, to, insert } }); };
/** The proposals of a loaded document. */
const listed = (doc: EditorDocument) => (doc.state ? proposalsOf(doc.state) : []);
const named = (events: [string, unknown][], name: string) => events.filter(([n]) => n === name).map(([, p]) => p);

describe("the merge arithmetic", () => {
  const base = Text.of(["a", "b", "c", "d"]);
  it("finds the lines a change touches and whether two lists meet", () => {
    const set = ChangeSet.of([{ from: 2, to: 3, insert: "B" }], base.length);
    expect(touchedLines(set, base)).toEqual([[2, 2]]);
    expect(spansMeet([[2, 2]], [[3, 4]])).toBe(false);
    expect(spansMeet([[2, 3]], [[3, 4]])).toBe(true);
  });

  it("merges edits on other lines and refuses edits on one line", () => {
    const mine = ChangeSet.of([{ from: 0, to: 1, insert: "A" }], base.length);
    const disk = ChangeSet.of([{ from: 6, to: 7, insert: "D" }], base.length);
    const plan = planRebase(base, mine, disk);
    expect(plan.kind).toBe("merge");
    if (plan.kind === "merge") expect(plan.onBuffer.apply(mine.apply(base)).toString()).toBe("A\nb\nc\nD");
    const clash = ChangeSet.of([{ from: 0, to: 0, insert: "x" }], base.length);
    expect(planRebase(base, mine, clash).kind).toBe("conflict");
  });

  it("refuses changes that do not fit, and diffs two texts", () => {
    expect(changeSetOf([{ from: 2, to: 1, insert: "" }], 5)).toBeNull();
    expect(changeSetOf([{ from: 0, to: 9, insert: "" }], 5)).toBeNull();
    const a = Text.of(["one", "two"]);
    const b = Text.of(["one", "2", "three"]);
    expect(diffChanges(a, b).apply(a).toString()).toBe("one\n2\nthree");
  });
});

describe("rebase", () => {
  it("brings the disk's changes into a clean buffer silently", async () => {
    const { doc, events } = await loaded("a\nb", { "ed.changes": () => ({ version: "v2", changes: [{ from: 0, to: 1, insert: "A" }] }) });
    await rebaseDocument(doc);
    expect(textOf(doc)).toBe("A\nb");
    expect(doc.base).toBe("v2");
    expect(doc.info.dirty).toBe(false);
    expect(named(events, "merged")).toEqual([]);
  });

  it("merges into a dirty buffer when no line is shared, and merge.undo takes it out", async () => {
    const { doc, events } = await loaded("a\nb\nc", { "ed.changes": () => ({ version: "v2", changes: [{ from: 4, to: 5, insert: "C" }] }) });
    type(doc, 0, 1, "A");
    await rebaseDocument(doc);
    expect(textOf(doc)).toBe("A\nb\nC");
    expect(doc.base).toBe("v2");
    expect(doc.info.dirty).toBe(true);
    expect(named(events, "merged")).toEqual([{ version: "v2", changes: 1, lines: [3], rev: doc.rev }]);
    expect(doc.changesSinceBase()).toEqual([{ from: 0, to: 1, insert: "A" }]);
    undoMerge(doc);
    expect(textOf(doc)).toBe("A\nb\nc");
  });

  it("asks when the disk changed a line the person changed, applying nothing", async () => {
    const { doc, events } = await loaded("a\nb", { "ed.changes": () => ({ version: "v2", changes: [{ from: 0, to: 1, insert: "Z" }] }) });
    type(doc, 1, 1, "!");
    await rebaseDocument(doc);
    expect(textOf(doc)).toBe("a!\nb");
    expect(doc.base).toBe("v1");
    expect(named(events, "conflict")).toEqual([{ theirs: "v2" }]);
  });

  it("Keep mine moves the base under the buffer; Take theirs takes the disk's text", async () => {
    const { doc, events, disk } = await loaded("a\nb");
    type(doc, 1, 1, "!");
    disk.text = "Z\nb";
    disk.version = "v2";
    await resolveConflict(doc, "mine");
    expect(textOf(doc)).toBe("a!\nb");
    expect(doc.base).toBe("v2");
    expect(doc.changesSinceBase()).toEqual([{ from: 0, to: 1, insert: "a!" }]);
    disk.text = "Y\nb";
    disk.version = "v3";
    await resolveConflict(doc, "theirs");
    expect(textOf(doc)).toBe("Y\nb");
    expect(doc.info.dirty).toBe(false);
    expect(named(events, "resolved").map((p) => (p as { choice: string }).choice)).toEqual(["mine", "theirs"]);
  });

  it("reads the file again on reload: true for a clean buffer, and asks for a dirty one", async () => {
    const { doc, events, disk } = await loaded("a", { "ed.changes": () => ({ version: disk.version, reload: true }) });
    disk.text = "new";
    disk.version = "v2";
    await rebaseDocument(doc);
    expect(textOf(doc)).toBe("new");
    type(doc, 0, 0, "x");
    disk.version = "v3";
    await rebaseDocument(doc);
    expect(textOf(doc)).toBe("xnew");
    expect(named(events, "conflict")).toEqual([{ theirs: "v3" }]);
  });

  it("a save that finds the disk changed merges, then saves again", async () => {
    let saves = 0;
    const { doc, calls } = await loaded("a\nb", {
      "ed.save": () => (++saves === 1 ? { conflict: { version: "v2" } } : { version: "v3" }),
      "ed.changes": () => ({ version: "v2", changes: [{ from: 2, to: 3, insert: "B" }] }),
    });
    type(doc, 0, 1, "A");
    await saveSynced(doc);
    expect(textOf(doc)).toBe("A\nB");
    expect(doc.base).toBe("v3");
    expect(calls.filter((c) => c.handler === "ed.save").at(-1)?.args).toMatchObject({ base: "v2", changes: [{ from: 0, to: 1, insert: "A" }] });
  });
});

describe("apply", () => {
  it("applies changes made against the base over the edits since, as one step", async () => {
    const { doc } = await loaded("a\nb");
    type(doc, 0, 0, ">");
    applyEdit(doc, { base: "v1", changes: [{ from: 2, to: 3, insert: "B" }], label: "Replace" });
    expect(textOf(doc)).toBe(">a\nB");
  });

  it("refuses another base and bad changes", async () => {
    const { doc, events } = await loaded("a");
    applyEdit(doc, { base: "v0", changes: [] });
    applyEdit(doc, { base: "v1", changes: [{ from: 0, to: 9, insert: "" }] });
    expect(named(events, "error").map((e) => (e as { code: string }).code)).toEqual(["changed", "bad-changes"]);
    expect(textOf(doc)).toBe("a");
  });
});

describe("inline proposals", () => {
  const show = (id: string, changes: unknown, base = "v1") => ({ id, base, label: "Edit by Assistant", changes });

  it("holds an agent's edit out of the buffer until accepted, as one step that leaves it unsaved", async () => {
    const { doc, events } = await loaded("a\nb\nc");
    type(doc, 0, 0, ">");
    expect(showProposalOf(doc, show("p1", [{ from: 4, to: 5, insert: "C" }]))).toBe(true);
    expect(textOf(doc)).toBe(">a\nb\nc");
    expect(listed(doc).map((p) => p.id)).toEqual(["p1"]);
    settleProposal(doc, "p1", "accept");
    expect(textOf(doc)).toBe(">a\nb\nC");
    expect(doc.info.dirty).toBe(true);
    expect(named(events, "proposal")).toEqual([{ id: "p1", outcome: "accepted" }]);
    expect(listed(doc)).toEqual([]);
  });

  it("is live on a line typed on and put back as it was", async () => {
    const { doc, events } = await loaded("a\nb");
    type(doc, 1, 1, "!");
    type(doc, 1, 2, "");
    showProposalOf(doc, show("p1", [{ from: 0, to: 1, insert: "A" }]));
    expect(named(events, "proposal")).toEqual([]);
    settleProposal(doc, "p1", "accept");
    expect(textOf(doc)).toBe("A\nb");
  });

  it("rejects, and clears without an event", async () => {
    const { doc, events } = await loaded("a\nb");
    showProposalOf(doc, show("p1", [{ from: 0, to: 1, insert: "A" }]));
    showProposalOf(doc, show("p2", [{ from: 2, to: 3, insert: "B" }]));
    settleProposal(doc, "p1", "reject");
    clearProposal(doc, { id: "p2" });
    expect(textOf(doc)).toBe("a\nb");
    expect(named(events, "proposal")).toEqual([{ id: "p1", outcome: "rejected" }]);
  });

  it("goes stale when its lines are edited, or when it comes for lines already edited", async () => {
    const { doc, events } = await loaded("a\nb");
    showProposalOf(doc, show("p1", [{ from: 2, to: 3, insert: "B" }]));
    type(doc, 3, 3, "!");
    expect(listed(doc)[0]?.changes).toBeNull();
    showProposalOf(doc, show("p2", [{ from: 2, to: 3, insert: "X" }]));
    showProposalOf(doc, show("p3", [{ from: 0, to: 1, insert: "A" }], "v0"));
    expect(named(events, "proposal")).toEqual([
      { id: "p1", outcome: "stale" },
      { id: "p2", outcome: "stale" },
      { id: "p3", outcome: "stale" },
    ]);
    settleProposal(doc, "p1", "dismiss");
    expect(listed(doc).map((p) => p.id)).toEqual(["p2", "p3"]);
  });
});

describe("the diff's sides and choices", () => {
  it("reads a side as a document or a source, and checks resolve's b", () => {
    expect(sideOf({ label: "Yours", doc: "a.rs" })).toEqual({ kind: "doc", label: "Yours", doc: "a.rs" });
    expect(sideOf({ label: "HEAD", source: "git.file", args: { ref: "HEAD" } })).toEqual({ kind: "source", label: "HEAD", source: "git.file", args: { ref: "HEAD" } });
    // The IDE layer needs both the slots and the file; ids that are not text, and a file that is not, are dropped.
    const ide = { label: "WC", source: "git.file", args: { ref: "worktree" } };
    expect(sideOf({ ...ide, extensions: ["files.editor.hover", 5, "files.editor.definition"], file: "src/a.rs" })).toEqual({ kind: "source", ...ide, extensions: ["files.editor.hover", "files.editor.definition"], file: "src/a.rs" });
    for (const half of [{ extensions: ["files.editor.hover"] }, { file: "src/a.rs" }, { extensions: [], file: "src/a.rs" }, { extensions: "files.editor.hover", file: "a" }, { extensions: ["files.editor.hover"], file: 5 }]) {
      expect(sideOf({ ...ide, ...half }), JSON.stringify(half)).toEqual({ kind: "source", ...ide });
    }
    expect(sideOf({ label: "x", source: "../evil" })).toBeNull();
    expect(sideOf("a.rs")).toBeNull();
    const source = sideOf({ label: "Disk", source: "ed" });
    const doc = sideOf({ label: "Yours", doc: "a" });
    expect(checkSides(doc, source, true)?.code).toBe("bad-side");
    expect(checkSides(source, doc, true)).toBeNull();
    expect(checkSides(null, doc, false)?.code).toBe("bad-side");
  });

  it("reads a source side through open and read, with its args", async () => {
    const b = backend({
      "git.file.open": () => ({ version: "h1", size: 7, lines: 2, eol: "\n", encoding: "utf-8", mode: "buffer" }),
      "git.file.read": (args) => ({ version: "h1", from: args.from, to: 2, text: "one\ntwo" }),
    });
    const text = await readSide(b.call, { kind: "source", label: "HEAD", source: "git.file", args: { path: "a.rs", ref: "HEAD" } });
    expect(text.toString()).toBe("one\ntwo");
    expect(b.calls[1]?.args).toEqual({ path: "a.rs", ref: "HEAD", version: "h1", from: 1, to: 2 });
  });

  it("splits a CRLF side as the editor does: no line keeps its \\r (a \\r-only line is drawn with no height)", async () => {
    const crlf = "v: '9.0'\r\n\r\nsettings:\r\n";
    const b = backend({ "git.side.open": () => ({ ...open(crlf), eol: "\r\n" }) });
    const text = await readSide(b.call, { kind: "source", label: "HEAD", source: "git.side", args: { path: "pnpm-lock.yaml" } });
    expect([...text.iterLines()]).toEqual(["v: '9.0'", "", "settings:", ""]);
    expect(text.eq(EditorState.create({ doc: crlf }).doc)).toBe(true);
  });

  it("refuses a binary side, a window and a pair over the limit", async () => {
    const side = { kind: "source" as const, label: "Disk", source: "ed", args: {} };
    await expect(readSide(backend({ "ed.open": () => ({ binary: true }) }).call, side)).rejects.toMatchObject({ code: "binary" });
    await expect(readSide(backend({ "ed.open": () => ({ ...open(""), mode: "window" }) }).call, side)).rejects.toMatchObject({ code: "too-large" });
    const big = Text.of(["x".repeat(DIFF_MAX_CHARS / 2 + 1)]);
    expect(overLimit(big, big)).toBe(true);
    expect(overLimit(big, Text.empty)).toBe(false);
  });

  it("Use a puts a's lines in b, Use b takes b's into a, hunk by hunk or all at once", () => {
    const a = Text.of(["one", "two", "three", "four"]);
    const b = Text.of(["one", "2", "three", "four", "five"]);
    const chunks = Chunk.build(a, b);
    expect(chunks).toHaveLength(2);
    const useA = ChangeSet.of(chunkEdits(chunks, a, b, true), b.length).apply(b);
    expect(useA.toString()).toBe(a.toString());
    const useB = ChangeSet.of(chunkEdits(chunks, b, a, false), a.length).apply(a);
    expect(useB.toString()).toBe(b.toString());
    const first = chunks[0];
    expect(first && hunkAt(chunks, first.fromB)).toBe(0);
    expect(hunkAt(chunks, 0)).toBe(-1);
  });
});

describe("the merged count", () => {
  it("counts a line once however many ranges change it", () => {
    const before = Text.of(["abc", "def", "ghi"]);
    const set = ChangeSet.of([{ from: 0, to: 1, insert: "A" }, { from: 2, to: 3, insert: "C" }, { from: 8, to: 9, insert: "G" }], before.length);
    expect(changedLinesAfter(set, set.apply(before))).toEqual({ count: 2, lines: [1, 3] });
  });
});

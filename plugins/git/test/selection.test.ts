// The Changes tree's selection (views/selection.ts) and its menu's plan (views/menu.ts), without a
// shell: the files a click or a key leaves selected, where a Shift range starts, the rows a menu
// acts on, and which of them Stage and Unstage apply to.

import { describe, expect, it } from "vitest";
import { everyChange, treeRows, type TreeRow } from "../views/changeTree.ts";
import { bulkLabels, planOf } from "../views/menu.ts";
import { afterSelect, allFiles, collapseTo, prune, sameKeys, targetsOf, type Gesture, type Selection } from "../views/selection.ts";
import { words } from "../views/strings.ts";
import { ok } from "./fakeBackend.ts";

const LABELS = { conflict: "Conflicts", staged: "Staged", unstaged: "Changes", untracked: "Untracked" };

const changes = ok({
  conflicts: [{ path: "src/merge.rs", letter: "UU" }],
  staged: [{ path: "runner.toml", letter: "M" }],
  unstaged: [{ path: "docs/a.md", letter: "M" }, { path: "docs/deep/b.md", letter: "M" }, { path: "old.txt", letter: "D" }, { path: "runner.toml", letter: "M" }],
  untracked: [{ path: "notes/new.md", letter: "?" }],
});

/** The tree's rows, the groups and folders of `closed` closed. */
function tree(closed: string[] = []): TreeRow[] {
  return treeRows(changes, new Set(closed), LABELS, "en");
}

const MERGE = "file:conflict:src/merge.rs";
const STAGED = "file:staged:runner.toml";
const DOCS = "dir:unstaged:docs";
const DEEP = "dir:unstaged:docs/deep";
const B = "file:unstaged:docs/deep/b.md";
const A = "file:unstaged:docs/a.md";
const OLD = "file:unstaged:old.txt";
const RUNNER = "file:unstaged:runner.toml";
const NEW = "file:untracked:notes/new.md";

const none: Selection = { keys: [], anchor: null };

/** A gesture on the row `key`: a click unless `via` says otherwise. */
function on(key: string, more: { ctrl?: boolean; shift?: boolean; via?: Gesture["via"]; anchor?: number } = {}): Gesture {
  return { key, via: more.via ?? "click", mods: { ctrl: more.ctrl ?? false, shift: more.shift ?? false }, ...(more.anchor === undefined ? {} : { anchor: more.anchor }) };
}

describe("the rows", () => {
  it("are the groups, their folders, then their files", () => {
    expect(tree().map((r) => r.key)).toEqual([
      "group:conflict", "dir:conflict:src", MERGE, "group:staged", STAGED, "group:unstaged", DOCS, DEEP, B, A, OLD, RUNNER, "group:untracked", "dir:untracked:notes", NEW,
    ]);
  });
});

describe("a click", () => {
  it("selects one file, which is where a range then starts", () => {
    expect(afterSelect({ keys: [A, OLD], anchor: A }, on(RUNNER), tree())).toEqual({ keys: [RUNNER], anchor: RUNNER, show: [] });
  });

  it("with Ctrl takes a file into the selection, and out of it", () => {
    const two = afterSelect({ keys: [A], anchor: A }, on(OLD, { ctrl: true }), tree());
    expect(two).toEqual({ keys: [A, OLD], anchor: OLD, show: [] });
    expect(afterSelect(two, on(A, { ctrl: true }), tree())).toEqual({ keys: [OLD], anchor: A, show: [] });
  });

  it("with Shift selects the files from the anchor to the row, either way, and keeps the anchor", () => {
    expect(afterSelect({ keys: [B], anchor: B }, on(RUNNER, { shift: true }), tree())).toEqual({ keys: [B, A, OLD, RUNNER], anchor: B, show: [] });
    expect(afterSelect({ keys: [OLD], anchor: OLD }, on(B, { shift: true }), tree())).toEqual({ keys: [B, A, OLD], anchor: OLD, show: [] });
    // A second Shift+click starts from the same anchor: the range is replaced, not grown.
    expect(afterSelect({ keys: [B, A, OLD, RUNNER], anchor: B }, on(A, { shift: true }), tree()).keys).toEqual([B, A]);
  });

  it("with Shift passes over the groups and folders between, across groups", () => {
    expect(afterSelect({ keys: [STAGED], anchor: STAGED }, on(A, { shift: true }), tree()).keys).toEqual([STAGED, B, A]);
  });

  it("with Ctrl+Shift adds the range to what is selected", () => {
    expect(afterSelect({ keys: [MERGE, OLD], anchor: OLD }, on(RUNNER, { ctrl: true, shift: true }), tree())).toEqual({ keys: [MERGE, OLD, RUNNER], anchor: OLD, show: [] });
  });

  it("on a row that is not there changes nothing", () => {
    expect(afterSelect({ keys: [A], anchor: A }, on("file:unstaged:gone.txt"), tree())).toEqual({ keys: [A], anchor: A, show: [] });
  });
});

describe("the anchor", () => {
  it("is kept by key: a folder closed above it does not move where the range starts", () => {
    // The shell still holds the anchor's old index (11, now the Untracked group).
    const rows = tree([DEEP]);
    expect(rows.findIndex((r) => r.key === OLD)).toBe(9);
    expect(afterSelect({ keys: [OLD], anchor: OLD }, on(RUNNER, { shift: true, anchor: 11 }), rows).keys).toEqual([OLD, RUNNER]);
  });

  it("falls back to the shell's index when its row no longer shows, and to the row itself without one", () => {
    const rows = tree();
    expect(afterSelect({ keys: [], anchor: "file:unstaged:gone.txt" }, on(RUNNER, { shift: true, anchor: 9 }), rows)).toEqual({ keys: [A, OLD, RUNNER], anchor: A, show: [] });
    expect(afterSelect(none, on(RUNNER, { shift: true }), rows)).toEqual({ keys: [RUNNER], anchor: RUNNER, show: [] });
    expect(afterSelect(none, on(RUNNER, { shift: true, anchor: 99 }), rows).keys).toEqual([RUNNER]);
  });

  it("is a group or a folder clicked too, though it is not selected", () => {
    const after = afterSelect({ keys: [NEW], anchor: NEW }, on(DOCS), tree());
    expect(after).toEqual({ keys: [NEW], anchor: DOCS, show: [] });
    expect(afterSelect(after, on(OLD, { shift: true }), tree()).keys).toEqual([B, A, OLD]);
  });
});

describe("a group or a folder", () => {
  it("is never selected itself: a click keeps the selection, an arrow or a right-click onto it empties it", () => {
    const sel = { keys: [A, OLD], anchor: OLD };
    expect(afterSelect(sel, on(DOCS), tree()).keys).toEqual([A, OLD]);
    expect(afterSelect(sel, on(DOCS, { via: "key" }), tree()).keys).toEqual([]);
    expect(afterSelect(sel, on("group:staged", { via: "menu" }), tree()).keys).toEqual([]);
  });

  it("with Ctrl takes every file beneath it, those in its folders too, and says what to open to show them", () => {
    const after = afterSelect({ keys: [OLD], anchor: OLD }, on(DOCS, { ctrl: true }), tree([DOCS, DEEP]));
    expect(after.keys).toEqual([OLD, A, B]);
    expect(after.anchor).toBe(DOCS);
    expect(after.show.sort()).toEqual([DOCS, DEEP, "group:unstaged"].sort());
  });

  it("with Ctrl takes them all out when all were in", () => {
    expect(afterSelect({ keys: [OLD, A, B], anchor: OLD }, on(DOCS, { ctrl: true }), tree())).toEqual({ keys: [OLD], anchor: DOCS, show: [] });
    // One missing: the click completes them rather than removing the rest.
    expect(afterSelect({ keys: [A], anchor: A }, on(DOCS, { ctrl: true }), tree()).keys).toEqual([A, B]);
  });

  it("with Ctrl on a group takes the group's files", () => {
    expect(afterSelect(none, on("group:unstaged", { ctrl: true }), tree()).keys).toEqual([A, B, OLD, RUNNER]);
  });

  it("with Shift takes the range and every file beneath it", () => {
    // From below: the range alone would stop at the folder's row and miss what is under it.
    const up = afterSelect({ keys: [OLD], anchor: OLD }, on(DEEP, { shift: true }), tree());
    expect(up.keys).toEqual([B, A, OLD]);
    const down = afterSelect({ keys: [STAGED], anchor: STAGED }, on(DOCS, { shift: true }), tree([DOCS]));
    expect(down.keys.sort()).toEqual([STAGED, A, B].sort());
    expect(down.show).toContain(DOCS);
  });

  it("is passed over by Shift+arrows, which open nothing", () => {
    expect(afterSelect({ keys: [STAGED], anchor: STAGED }, on(DOCS, { shift: true, via: "key" }), tree([DOCS]))).toEqual({ keys: [STAGED], anchor: STAGED, show: [] });
  });

  it("closed inside a range is passed over: its files do not show", () => {
    expect(afterSelect({ keys: [STAGED], anchor: STAGED }, on(OLD, { shift: true }), tree([DOCS])).keys).toEqual([STAGED, OLD]);
  });
});

describe("the keys", () => {
  it("select every file shown on Ctrl+A", () => {
    expect(allFiles(tree([DOCS]))).toEqual([MERGE, STAGED, OLD, RUNNER, NEW]);
  });

  it("fall back to the focused row on Escape, a file's alone", () => {
    const sel = { keys: [A, OLD, RUNNER], anchor: A };
    expect(collapseTo(sel, OLD, tree())).toEqual({ keys: [OLD], anchor: A });
    expect(collapseTo(sel, DOCS, tree())).toEqual({ keys: [], anchor: A });
    expect(collapseTo(sel, undefined, tree())).toEqual({ keys: [], anchor: A });
  });

  it("leave selected only the files that show, in the tree's order", () => {
    expect(prune([RUNNER, B, "file:unstaged:gone.txt", A], tree([DEEP]))).toEqual([A, RUNNER]);
    expect(sameKeys([A, B], [B, A])).toBe(true);
    expect(sameKeys([A], [A, B])).toBe(false);
  });
});

describe("what a menu acts on", () => {
  const keysOf = (rows: TreeRow[]): string[] => rows.map((r) => r.key);

  it("is the selection for a right-click inside it, and the row alone outside it", () => {
    expect(keysOf(targetsOf([OLD, A], A, "mouse", tree()))).toEqual([A, OLD]);
    expect(keysOf(targetsOf([OLD, A], RUNNER, "mouse", tree()))).toEqual([RUNNER]);
  });

  it("is a group's or a folder's own for a right-click on it, whatever is selected", () => {
    expect(keysOf(targetsOf([A, B], DOCS, "mouse", tree()))).toEqual([DOCS]);
  });

  it("is nothing for a right-click off the rows: the list's own menu", () => {
    expect(targetsOf([A], undefined, "mouse", tree())).toEqual([]);
  });

  it("is the selection for the Menu key, and the focused row when nothing is selected", () => {
    expect(keysOf(targetsOf([OLD, A], RUNNER, "key", tree()))).toEqual([A, OLD]);
    expect(keysOf(targetsOf([], DOCS, "key", tree()))).toEqual([DOCS]);
    expect(keysOf(targetsOf([A], undefined, "key", tree()))).toEqual([A]);
  });
});

describe("which files Stage and Unstage apply to", () => {
  const w = words("en");
  const rowsOf = (...keys: string[]): TreeRow[] => tree().filter((r) => keys.includes(r.key));

  it("stages a file under Changes or Untracked and unstages one under Staged, without a count", () => {
    const plan = planOf(rowsOf(A));
    expect(plan).toMatchObject({ count: 1, many: false, stage: ["docs/a.md"], unstage: [] });
    expect(plan.one?.key).toBe(A);
    expect(bulkLabels(plan, w)).toEqual({ stage: "Stage", unstage: "Unstage" });
    expect(planOf(rowsOf(STAGED))).toMatchObject({ stage: [], unstage: ["runner.toml"] });
    expect(planOf(rowsOf(NEW))).toMatchObject({ stage: ["notes/new.md"], unstage: [] });
  });

  it("says how many of several each applies to", () => {
    const plan = planOf(rowsOf(STAGED, A, OLD, NEW));
    expect(plan).toMatchObject({ count: 4, many: true, one: null, stage: ["docs/a.md", "old.txt", "notes/new.md"], unstage: ["runner.toml"] });
    expect(bulkLabels(plan, w)).toEqual({ stage: "Stage 3 files", unstage: "Unstage 1 file" });
    // What applies to none keeps its plain name: the entry is greyed.
    expect(bulkLabels(planOf(rowsOf(A, OLD)), w)).toEqual({ stage: "Stage 2 files", unstage: "Unstage" });
  });

  it("counts the files beneath a group or a folder, and always says the count", () => {
    const plan = planOf(rowsOf(DOCS));
    expect(plan).toMatchObject({ count: 2, many: true, one: null, stage: ["docs/a.md", "docs/deep/b.md"] });
    expect(bulkLabels(planOf(rowsOf(DEEP)), w).stage).toBe("Stage 1 file");
    expect(planOf(rowsOf("group:staged"))).toMatchObject({ count: 1, unstage: ["runner.toml"] });
  });

  it("names once a file staged and changed again, selected in both groups", () => {
    expect(planOf(rowsOf(STAGED, RUNNER))).toMatchObject({ count: 2, stage: ["runner.toml"], unstage: ["runner.toml"] });
  });

  it("marks a conflict resolved only as the one file: never among several, nor through its folder or group", () => {
    expect(planOf(rowsOf(MERGE)).stage).toEqual(["src/merge.rs"]);
    expect(planOf(rowsOf(MERGE, A)).stage).toEqual(["docs/a.md"]);
    expect(planOf(rowsOf("dir:conflict:src")).stage).toEqual([]);
    expect(planOf(rowsOf("group:conflict")).stage).toEqual([]);
  });

  it("stages all changes as everything when the list is complete, else by path, never a conflict", () => {
    expect(everyChange(changes, false)).toEqual({ paths: ["docs/a.md", "docs/deep/b.md", "old.txt", "runner.toml", "notes/new.md"] });
    const clean = ok({ staged: [{ path: "a.txt", letter: "M" }], unstaged: [{ path: "b.txt", letter: "M" }], untracked: [{ path: "c.txt", letter: "?" }] });
    expect(everyChange(clean, false)).toEqual({ all: true });
    expect(everyChange(clean, true)).toEqual({ paths: ["b.txt", "c.txt"] });
    expect(everyChange(ok({ staged: [{ path: "a.txt", letter: "M" }] }), false)).toBeNull();
  });
});

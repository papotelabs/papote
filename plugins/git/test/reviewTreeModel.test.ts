// The Review list's logic (views/reviewTreeModel.ts), without a view: the kept options, the filter and
// chips, sorting, where viewed files go, the rows of the tree and of the flat list, folder counts,
// and the moves (next unviewed, previous / next, selection).

import { describe, expect, it } from "vitest";
import type { ReviewMark, ReviewRow } from "../shared/review.ts";
import { fileKey, folderKey } from "../views/changeTree.ts";
import {
  DEFAULT_OPTIONS,
  allFolders,
  allViewed,
  countsOf,
  fileOrder,
  filterFiles,
  foldersAbove,
  isEdited,
  isViewed,
  listRows,
  moveRow,
  neighbour,
  nextUnviewed,
  pathOfKey,
  placeViewed,
  readOptions,
  sortFiles,
  summarize,
  viewedFolders,
  type ReviewOptions,
} from "../views/reviewTreeModel.ts";

const row = (path: string, review: ReviewMark = "unreviewed", more: Partial<ReviewRow> = {}): ReviewRow => ({ path, letter: "M", review, id: `id-${path}`, ...more });
const opts = (patch: Partial<ReviewOptions> = {}): ReviewOptions => ({ ...DEFAULT_OPTIONS, ...patch });
const paths = (files: readonly ReviewRow[]): string[] => files.map((f) => f.path);
const none = new Set<string>();
const ALL = { text: "", chip: "all" } as const;

describe("readOptions", () => {
  it("gives the defaults for nothing, a non-object or null", () => {
    for (const kept of [undefined, null, 3, "x"]) expect(readOptions(kept)).toEqual(DEFAULT_OPTIONS);
  });

  it("reads each valid field back", () => {
    const kept = { layout: "split", hideWhitespace: true, whitespaceChosen: true, list: "flat", sort: "status", viewed: "hidden", compact: false };
    expect(readOptions(kept)).toEqual(kept);
    expect(readOptions({ hideWhitespace: false }).whitespaceChosen).toBe(false);
    expect(readOptions({ layout: "inline" }).layout).toBe("inline");
  });

  it("falls back to the default for each field that is not valid", () => {
    const bad = { layout: "wide", hideWhitespace: "yes", whitespaceChosen: "yes", list: "grid", sort: 1, viewed: "gone", compact: null };
    expect(readOptions(bad)).toEqual(DEFAULT_OPTIONS);
  });
});

describe("isViewed and isEdited", () => {
  it("tell a reviewed file from a modified one; an unreviewed one is neither", () => {
    expect([isViewed(row("a", "reviewed")), isEdited(row("a", "reviewed"))]).toEqual([true, false]);
    expect([isViewed(row("a", "modified")), isEdited(row("a", "modified"))]).toEqual([false, true]);
    expect([isViewed(row("a")), isEdited(row("a"))]).toEqual([false, false]);
  });
});

describe("filterFiles", () => {
  const files = [row("src/Main.ts", "reviewed"), row("src/util.ts", "modified"), row("docs/new.md", "unreviewed", { letter: "R", from: "docs/old.md" })];

  it("keeps everything for an empty or blank filter", () => {
    expect(filterFiles(files, ALL, opts())).toHaveLength(3);
    expect(filterFiles(files, { text: "   ", chip: "all" }, opts())).toHaveLength(3);
  });

  it("matches the path without regard to case, and a renamed file by its old path too", () => {
    expect(paths(filterFiles(files, { text: "MAIN", chip: "all" }, opts()))).toEqual(["src/Main.ts"]);
    expect(paths(filterFiles(files, { text: " old.md ", chip: "all" }, opts()))).toEqual(["docs/new.md"]);
  });

  it("gives an empty list when nothing matches", () => {
    expect(filterFiles(files, { text: "zzz", chip: "all" }, opts())).toEqual([]);
  });

  it("shows only the files not viewed under Unviewed (edited ones included)", () => {
    expect(paths(filterFiles(files, { text: "", chip: "unviewed" }, opts()))).toEqual(["src/util.ts", "docs/new.md"]);
  });

  it("shows only the edited files under Edited", () => {
    expect(paths(filterFiles(files, { text: "", chip: "edited" }, opts()))).toEqual(["src/util.ts"]);
  });

  it("combines the text with a chip", () => {
    expect(filterFiles(files, { text: "docs", chip: "edited" }, opts())).toEqual([]);
  });

  it("leaves out viewed files when Viewed files is Hidden", () => {
    expect(paths(filterFiles(files, ALL, opts({ viewed: "hidden" })))).toEqual(["src/util.ts", "docs/new.md"]);
  });

  it("handles no file at all", () => {
    expect(filterFiles([], ALL, opts())).toEqual([]);
  });
});

describe("sortFiles", () => {
  it("sorts by path with numbers in order, and returns a copy", () => {
    const files = [row("f10.ts"), row("f2.ts"), row("a/z.ts")];
    expect(paths(sortFiles(files, "path", "en"))).toEqual(["a/z.ts", "f2.ts", "f10.ts"]);
    expect(paths(files)).toEqual(["f10.ts", "f2.ts", "a/z.ts"]);
  });

  it("puts the most changed first, equal ones by path, a file with no counts last", () => {
    const files = [row("c", "unreviewed", { added: 1 }), row("b", "unreviewed", { added: 5, removed: 5 }), row("a", "unreviewed", { added: 10 }), row("d")];
    expect(paths(sortFiles(files, "changes", "en"))).toEqual(["a", "b", "c", "d"]);
  });

  it("orders by status A, M, R, C, D, an unknown letter last, then by path", () => {
    const at = (path: string, letter: string): ReviewRow => row(path, "unreviewed", { letter });
    const files = [at("z", "D"), at("y", "?"), at("x", "C"), at("w", "R100"), at("v", "M"), at("u", "A"), at("t", "M")];
    expect(paths(sortFiles(files, "status", "en"))).toEqual(["u", "t", "v", "w", "x", "z", "y"]);
  });
});

describe("placeViewed", () => {
  const files = [row("a", "reviewed"), row("b"), row("c", "reviewed"), row("d", "modified")];

  it("keeps the order in place and for Hidden (hiding is the filter's job)", () => {
    expect(paths(placeViewed(files, "inplace"))).toEqual(["a", "b", "c", "d"]);
    expect(paths(placeViewed(files, "hidden"))).toEqual(["a", "b", "c", "d"]);
  });

  it("moves the viewed files after the others, each part keeping its order", () => {
    expect(paths(placeViewed(files, "end"))).toEqual(["b", "d", "a", "c"]);
  });
});

describe("listRows", () => {
  const files = [row("src/b.ts", "reviewed", { added: 2 }), row("src/a.ts", "unreviewed", { added: 1 }), row("README.md", "unreviewed"), row("docs/guide/x.md", "reviewed")];

  it("draws a flat list of whole paths, sorted", () => {
    const rows = listRows(files, opts({ list: "flat" }), none, "en");
    expect(rows.map((r) => [r.label, r.depth, r.kind])).toEqual([
      ["docs/guide/x.md", 0, "file"],
      ["README.md", 0, "file"],
      ["src/a.ts", 0, "file"],
      ["src/b.ts", 0, "file"],
    ]);
    expect(rows[0]?.key).toBe(fileKey("unstaged", "docs/guide/x.md"));
  });

  it("draws folders first with compact names and viewed counts, then the files", () => {
    const rows = listRows(files, opts(), none, "en");
    expect(rows.map((r) => [r.kind, r.label, r.depth, r.viewed, r.total])).toEqual([
      ["folder", "docs/guide", 0, 1, 1],
      ["file", "x.md", 1, undefined, undefined],
      ["folder", "src", 0, 1, 2],
      ["file", "a.ts", 1, undefined, undefined],
      ["file", "b.ts", 1, undefined, undefined],
      ["file", "README.md", 0, undefined, undefined],
    ]);
    expect(rows.filter((r) => r.kind === "folder").every((r) => r.expanded === true)).toBe(true);
  });

  it("nests every folder when compacting is off", () => {
    const rows = listRows(files, opts({ compact: false }), none, "en");
    expect(rows.filter((r) => r.kind === "folder").map((r) => [r.label, r.depth])).toEqual([["docs", 0], ["guide", 1], ["src", 0]]);
  });

  it("leaves out the rows under a collapsed folder but keeps its count", () => {
    const rows = listRows(files, opts(), new Set([folderKey("unstaged", "src")]), "en");
    expect(rows.map((r) => r.label)).toEqual(["docs/guide", "x.md", "src", "README.md"]);
    expect(rows.find((r) => r.label === "src")).toMatchObject({ expanded: false, viewed: 1, total: 2 });
  });

  it("sorts the files of a folder by the option, and puts viewed ones at the end of their folder", () => {
    expect(listRows(files, opts({ sort: "changes", viewed: "end" }), none, "en").filter((r) => r.file && r.depth === 1 && r.file.path.startsWith("src/")).map((r) => r.label)).toEqual(["a.ts", "b.ts"]);
    const rows = listRows([row("d/a", "reviewed"), row("d/b"), row("d/c", "reviewed"), row("d/e")], opts({ viewed: "end" }), none, "en");
    expect(rows.filter((r) => r.kind === "file").map((r) => r.label)).toEqual(["b", "e", "a", "c"]);
  });

  it("counts only the files that are shown", () => {
    const shown = files.filter((f) => f.path !== "src/a.ts");
    expect(listRows(shown, opts(), none, "en").find((r) => r.label === "src")).toMatchObject({ viewed: 1, total: 1 });
  });

  it("gives no rows for no file", () => {
    expect(listRows([], opts(), none, "en")).toEqual([]);
    expect(listRows([], opts({ list: "flat" }), none, "en")).toEqual([]);
  });

  it("gives one row for one file", () => {
    expect(listRows([row("only.ts")], opts(), none, "en").map((r) => r.label)).toEqual(["only.ts"]);
  });

  it("draws a deleted and a renamed file like the others", () => {
    const rows = listRows([row("old.ts", "unreviewed", { letter: "D" }), row("src/new.ts", "unreviewed", { letter: "R", from: "src/was.ts" })], opts(), none, "en");
    expect(rows.filter((r) => r.file).map((r) => [r.file?.letter, r.file?.from])).toEqual([["R", "src/was.ts"], ["D", undefined]]);
  });
});

describe("fileOrder", () => {
  it("lists the paths as the rows show them, collapsed folders included", () => {
    const files = [row("z.ts"), row("src/b.ts"), row("src/a.ts")];
    expect(fileOrder(files, opts(), "en")).toEqual(["src/a.ts", "src/b.ts", "z.ts"]);
    expect(fileOrder(files, opts({ list: "flat", sort: "path" }), "en")).toEqual(["src/a.ts", "src/b.ts", "z.ts"]);
    expect(fileOrder([], opts(), "en")).toEqual([]);
  });
});

describe("folders", () => {
  const files = [row("a/b/one.ts", "reviewed"), row("a/b/two.ts", "reviewed"), row("a/c/three.ts"), row("top.ts", "reviewed")];

  it("names the folders whose files are all viewed", () => {
    expect(viewedFolders(files, true)).toEqual([folderKey("unstaged", "a/b")]);
    expect(viewedFolders(files, false)).toEqual([folderKey("unstaged", "a/b")]);
  });

  it("names none when nothing is viewed or there is no file", () => {
    expect(viewedFolders([row("a/b.ts")], true)).toEqual([]);
    expect(viewedFolders([], true)).toEqual([]);
  });

  it("lists every folder for Collapse all, compact or not", () => {
    expect(allFolders(files, true).sort()).toEqual(["a", "a/b", "a/c"].map((p) => folderKey("unstaged", p)).sort());
    expect(allFolders([row("x/y/z.ts")], true)).toEqual([folderKey("unstaged", "x/y")]);
    expect(allFolders([row("x/y/z.ts")], false)).toEqual([folderKey("unstaged", "x"), folderKey("unstaged", "x/y")]);
    expect(allFolders([row("top.ts")], true)).toEqual([]);
  });

  it("lists the folders above a file, none for a top-level file or an unknown path", () => {
    expect(foldersAbove("a/b/one.ts", true, files)).toEqual([folderKey("unstaged", "a"), folderKey("unstaged", "a/b")]);
    expect(foldersAbove("x/y/z.ts", true, [row("x/y/z.ts")])).toEqual([folderKey("unstaged", "x/y")]);
    expect(foldersAbove("x/y/z.ts", false, [row("x/y/z.ts")])).toEqual([folderKey("unstaged", "x"), folderKey("unstaged", "x/y")]);
    expect(foldersAbove("top.ts", true, files)).toEqual([]);
    expect(foldersAbove("nope.ts", true, files)).toEqual([]);
  });
});

describe("summarize, countsOf and allViewed", () => {
  const files = [row("a", "reviewed", { added: 3, removed: 1 }), row("b", "modified", { added: 2 }), row("c", "unreviewed", { removed: 4 }), row("d")];

  it("sums the files, the marks and the lines", () => {
    expect(summarize(files)).toEqual({ total: 4, viewed: 1, edited: 1, added: 5, removed: 5 });
    expect(countsOf(files)).toEqual({ reviewed: 1, modified: 1, unreviewed: 2 });
  });

  it("is all zeros for an empty change", () => {
    expect(summarize([])).toEqual({ total: 0, viewed: 0, edited: 0, added: 0, removed: 0 });
    expect(countsOf([])).toEqual({ reviewed: 0, modified: 0, unreviewed: 0 });
  });

  it("says all viewed only for a non-empty list of viewed files", () => {
    expect(allViewed([])).toBe(false);
    expect(allViewed(files)).toBe(false);
    expect(allViewed([row("a", "reviewed")])).toBe(true);
    expect(allViewed([row("a", "reviewed"), row("b", "modified")])).toBe(false);
  });
});

describe("nextUnviewed", () => {
  const files = [row("a", "reviewed"), row("b"), row("c", "reviewed"), row("d", "modified")];
  const map = new Map(files.map((f) => [f.path, f]));
  const order = ["a", "b", "c", "d"];

  it("starts from the top when there is no current file", () => {
    expect(nextUnviewed(order, map, null)).toBe("b");
  });

  it("goes to the next file not viewed, an edited one counting as not viewed", () => {
    expect(nextUnviewed(order, map, "b")).toBe("d");
  });

  it("goes round the end of the list", () => {
    expect(nextUnviewed(order, map, "d")).toBe("b");
  });

  it("gives null when the current file is the only one left, or all are viewed, or the list is empty", () => {
    expect(nextUnviewed(["a", "b"], new Map([["a", row("a", "reviewed")], ["b", row("b")]]), "b")).toBeNull();
    expect(nextUnviewed(["a"], new Map([["a", row("a", "reviewed")]]), null)).toBeNull();
    expect(nextUnviewed([], new Map(), null)).toBeNull();
  });

  it("skips a path the files do not know", () => {
    expect(nextUnviewed(["ghost", "b"], map, null)).toBe("b");
  });

  it("starts from the top when the current file is not in the order", () => {
    expect(nextUnviewed(order, map, "elsewhere")).toBe("b");
  });
});

describe("neighbour", () => {
  const order = ["a", "b", "c"];

  it("steps one place, with no wrapping", () => {
    expect(neighbour(order, "b", 1)).toBe("c");
    expect(neighbour(order, "b", -1)).toBe("a");
    expect(neighbour(order, "c", 1)).toBeNull();
    expect(neighbour(order, "a", -1)).toBeNull();
  });

  it("gives the first file going forward and the last going back when there is no current one", () => {
    expect(neighbour(order, null, 1)).toBe("a");
    expect(neighbour(order, null, -1)).toBe("c");
    expect(neighbour(order, "gone", 1)).toBe("a");
  });

  it("gives null for an empty order", () => {
    expect(neighbour([], null, 1)).toBeNull();
    expect(neighbour([], "a", -1)).toBeNull();
  });
});

describe("moveRow and pathOfKey", () => {
  const rows = listRows([row("src/a.ts"), row("src/b.ts")], opts(), none, "en");
  const keys = rows.map((r) => r.key);

  it("moves one row, kept inside the list", () => {
    expect(moveRow(rows, keys[0] ?? null, 1)).toBe(keys[1]);
    expect(moveRow(rows, keys[1] ?? null, -1)).toBe(keys[0]);
    expect(moveRow(rows, keys[0] ?? null, -1)).toBe(keys[0]);
    expect(moveRow(rows, keys[2] ?? null, 1)).toBe(keys[2]);
  });

  it("gives the first row going down and the last going up when none is selected or the key is unknown", () => {
    expect(moveRow(rows, null, 1)).toBe(keys[0]);
    expect(moveRow(rows, null, -1)).toBe(keys[2]);
    expect(moveRow(rows, "file:unstaged:gone", 1)).toBe(keys[0]);
  });

  it("gives null for no rows", () => {
    expect(moveRow([], null, 1)).toBeNull();
    expect(moveRow([], "x", -1)).toBeNull();
  });

  it("names the path of a file's key and none for a folder's or an unknown key", () => {
    expect(pathOfKey(rows, fileKey("unstaged", "src/a.ts"))).toBe("src/a.ts");
    expect(pathOfKey(rows, folderKey("unstaged", "src"))).toBeNull();
    expect(pathOfKey(rows, "nope")).toBeNull();
  });
});

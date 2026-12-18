// Compact folders (views/changeTree.ts): a chain of folders with one folder and no file each shows
// as one `a/b/c` row, acting on the deepest folder. The pure compaction, then the rows it gives.

import { describe, expect, it } from "vitest";
import { compactDirs, dirsOf, treeRows, type Dir } from "../views/changeTree.ts";
import { ok } from "./fakeBackend.ts";

const LABELS = { conflict: "Conflicts", staged: "Staged", unstaged: "Changes", untracked: "Untracked" };

/** Changed files at `paths`, all modified. */
const rowsOf = (...paths: string[]) => paths.map((path) => ({ path, letter: "M" }));

/** A folder's compacted tree, as `label (path)` with its subfolders and files nested, to compare whole. */
interface Shape {
  label: string;
  path: string;
  files: string[];
  dirs: Shape[];
}
const shape = (dir: Dir): Shape => ({ label: dir.label, path: dir.path, files: dir.files.map((f) => f.path), dirs: [...dir.dirs.values()].map(shape) });

describe("compactDirs", () => {
  it("joins a chain of single folders into one named a/b/c, at the deepest path", () => {
    const root = compactDirs(dirsOf(rowsOf("a/b/c/x.ts")));
    expect(shape(root).dirs).toEqual([{ label: "a/b/c", path: "a/b/c", files: ["a/b/c/x.ts"], dirs: [] }]);
    expect([...root.dirs.keys()]).toEqual(["a/b/c"]);
    expect([...root.dirs.values()][0]?.paths).toEqual(["a/b/c/x.ts"]);
  });

  it("stops a chain at the folder that holds files, and goes on below it", () => {
    const root = compactDirs(dirsOf(rowsOf("a/b/f.ts", "a/b/c/d/g.ts")));
    expect(shape(root).dirs).toEqual([
      { label: "a/b", path: "a/b", files: ["a/b/f.ts"], dirs: [{ label: "c/d", path: "a/b/c/d", files: ["a/b/c/d/g.ts"], dirs: [] }] },
    ]);
  });

  it("does not compact a folder with two folders, but compacts the chains below it", () => {
    const root = compactDirs(dirsOf(rowsOf("a/b/c/x.ts", "a/d/e/y.ts")));
    expect(shape(root).dirs).toEqual([
      {
        label: "a",
        path: "a",
        files: [],
        dirs: [
          { label: "b/c", path: "a/b/c", files: ["a/b/c/x.ts"], dirs: [] },
          { label: "d/e", path: "a/d/e", files: ["a/d/e/y.ts"], dirs: [] },
        ],
      },
    ]);
  });

  it("leaves root-level files at the root and a one-level folder as it is", () => {
    const root = compactDirs(dirsOf(rowsOf("top.ts", "src/x.ts")));
    expect(root.files.map((f) => f.path)).toEqual(["top.ts"]);
    expect(shape(root).dirs).toEqual([{ label: "src", path: "src", files: ["src/x.ts"], dirs: [] }]);
  });

  it("does not change the tree it is given", () => {
    const tree = dirsOf(rowsOf("a/b/c/x.ts"));
    compactDirs(tree);
    expect([...tree.dirs.keys()]).toEqual(["a"]);
    expect(tree.dirs.get("a")?.label).toBe("a");
  });
});

describe("treeRows with compact folders", () => {
  const changes = ok({ unstaged: rowsOf("a/b/c/x.ts", "a/b/c/y.ts", "top.ts") });
  const rows = (compact: boolean, closed: string[] = []) => treeRows(changes, new Set(closed), LABELS, "en", compact);

  it("shows the chain as one folder row at the group's depth + 1, keyed on the deepest path", () => {
    const folders = rows(true).filter((r) => r.kind === "folder");
    expect(folders.map((r) => [r.key, r.label, r.depth, r.paths])).toEqual([["dir:unstaged:a/b/c", "a/b/c", 1, ["a/b/c/x.ts", "a/b/c/y.ts"]]]);
  });

  it("collapses on the deepest key, hiding its files", () => {
    const keys = rows(true, ["dir:unstaged:a/b/c"]).map((r) => r.key);
    expect(keys).toEqual(["group:unstaged", "dir:unstaged:a/b/c", "file:unstaged:top.ts"]);
  });

  it("keeps the nested rows when off", () => {
    expect(rows(false).filter((r) => r.kind === "folder").map((r) => r.label)).toEqual(["a", "b", "c"]);
  });
});

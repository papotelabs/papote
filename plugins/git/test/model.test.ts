// The views' logic alone: the address, the links, which changes a file has, the sides `ui-diff`
// reads, and the checks on the backend's answers.

import { describe, expect, it } from "vitest";
import { asChanges, asFileDiff } from "../shared/types.ts";
import { setViewedFolder } from "../views/folder.ts";
import { DIFF_EXTENSIONS, changesOf, defaultLayout, diffHref, diffSides, editorHref, letterTone, onDisk, pickChange, readPlace, routePlace, splitPath } from "../views/model.ts";
import { words } from "../views/strings.ts";
import { fileDiff, ok } from "./fakeBackend.ts";

describe("the Git tab's address", () => {
  it("reads the file and the side, and ignores a side it does not know", () => {
    expect(readPlace({ path: ["src", "a.rs"], query: { side: "staged" } })).toEqual({ path: "src/a.rs", side: "staged", view: null });
    expect(readPlace({ path: [], query: { side: "nope" } })).toEqual({ path: "", side: null, view: null });
    expect(readPlace({ path: ["a"], query: { side: "conflict", view: "blame" } })).toEqual({ path: "a", side: "conflict", view: "blame" });
    expect(readPlace({ path: ["a"], query: { view: "nope" } }).view).toBeNull();
    expect(routePlace({ route: { tab: "files", path: ["x"] } })).toBeNull();
    expect(routePlace({ route: { tab: "git", path: ["x"], query: { side: "untracked" } } })).toEqual({ path: "x", side: "untracked" });
  });

  it("links a row to its diff and a file to Files' tab, each segment encoded", () => {
    expect(diffHref("src/my file.rs", "unstaged")).toBe("papote:git/src/my%20file.rs?side=unstaged");
    expect(editorHref("src/a.rs")).toBe("papote:files/src/a.rs");
    expect(splitPath("a/b/c.ts")).toEqual({ name: "c.ts", dir: "a/b" });
    expect(splitPath("c.ts")).toEqual({ name: "c.ts", dir: "" });
  });
});

describe("the changes of a file", () => {
  const changes = ok({ staged: [{ path: "a.txt", letter: "M" }], unstaged: [{ path: "a.txt", letter: "M" }, { path: "b.txt", letter: "D" }] });

  it("finds both changes of a file staged and changed again, and picks the one asked", () => {
    const found = changesOf(changes, "a.txt");
    expect(found.map((f) => f.side)).toEqual(["staged", "unstaged"]);
    expect(pickChange(found, "unstaged")?.side).toBe("unstaged");
    expect(pickChange(found, "untracked")?.side).toBe("staged");
    expect(pickChange(changesOf(changes, "zzz"), null)).toBeNull();
  });

  it("gives each letter a tone; a conflict is always danger", () => {
    expect([letterTone("M", "unstaged"), letterTone("A", "staged"), letterTone("D", "unstaged"), letterTone("?", "untracked"), letterTone("M", "conflict")]).toEqual(["warning", "success", "danger", "success", "danger"]);
  });

  it("reads the sides through the backend as they are, whatever the whitespace option", () => {
    const sides = diffSides(fileDiff("a.txt", { whitespace: "ignore-all" }), { a: "Staged", b: "Working folder" });
    expect(sides.a).toEqual({ label: "Staged", source: "side", args: { path: "a.txt", ref: "index" } });
    expect(diffSides(fileDiff("a.txt"), { a: "x", b: "y" }).b).toMatchObject({ label: "y", source: "side", args: { path: "a.txt", ref: "worktree" } });
    expect(onDisk(fileDiff("gone.txt", { b: { ref: "empty", path: "gone.txt", size: 0 } }))).toBe(false);
    expect([defaultLayout("compact"), defaultLayout("regular"), defaultLayout("wide")]).toEqual(["inline", "split", "split"]);
  });
});

describe("the IDE layer of a diff's side b", () => {
  const labels = { a: "x", b: "y" };

  it("asks the editor's slots, except the changes the diff draws, for the working copy", () => {
    const b = diffSides(fileDiff("a.txt"), labels).b;
    expect(b).toMatchObject({ file: "a.txt", extensions: [...DIFF_EXTENSIONS] });
    expect(DIFF_EXTENSIONS).toContain("files.editor.hover");
    expect(DIFF_EXTENSIONS).toContain("files.editor.references");
    expect(DIFF_EXTENSIONS).toContain("files.editor.rename");
    expect(DIFF_EXTENSIONS).toContain("files.editor.actions");
    expect(DIFF_EXTENSIONS).toContain("files.editor.symbols");
    expect(DIFF_EXTENSIONS).toContain("files.editor.highlights");
    expect(DIFF_EXTENSIONS).toEqual(expect.arrayContaining(["files.editor.inlay-hints", "files.editor.folding"]));
    expect(DIFF_EXTENSIONS).not.toContain("files.editor.changes");
  });

  it("gives a side that is another revision, and side a, none", () => {
    const staged = fileDiff("a.txt", { side: "staged", a: { ref: "head", path: "a.txt", size: 1 }, b: { ref: "index", path: "a.txt", size: 1 } });
    const sides = diffSides(staged, labels);
    expect(sides.a).not.toHaveProperty("extensions");
    expect(sides.b).not.toHaveProperty("extensions");
    expect(sides.b).not.toHaveProperty("file");
    expect(diffSides(fileDiff("a.txt"), labels).a).not.toHaveProperty("extensions");
  });

  it("gives none while a worktree is looked at: Files' backend answers about the main checkout", () => {
    setViewedFolder("fix-x");
    try {
      expect(diffSides(fileDiff("a.txt"), labels).b).not.toHaveProperty("extensions");
    } finally {
      setViewedFolder(null);
    }
  });

  it("opens a place at its line in Files' tab", () => {
    expect(editorHref("src/lib.rs", 7)).toBe("papote:files/src/lib.rs?line=7");
    expect(editorHref("src/lib.rs")).toBe("papote:files/src/lib.rs");
  });
});

describe("the answers' checks", () => {
  it("takes a well-formed changes answer and an edge state, and refuses a broken one", () => {
    expect(asChanges(ok())?.state).toBe("ok");
    expect(asChanges({ state: "not-repository", message: "x is not a Git repository" })).toEqual({ state: "not-repository", message: "x is not a Git repository" });
    expect(asChanges({ state: "ok" })).toBeNull();
    expect(asChanges({ ...ok(), staged: [{ path: 3 }] })).toBeNull();
    expect(asChanges({ state: "weird", message: "?" })).toBeNull();
  });

  it("takes a file answer and refuses one with an unknown side", () => {
    expect(asFileDiff(fileDiff("a.txt"))?.path).toBe("a.txt");
    expect(asFileDiff({ ...fileDiff("a.txt"), a: { ref: "elsewhere", path: "a.txt", size: 1 } })).toBeNull();
  });
});

describe("the words", () => {
  it("count with the locale's plural and fall back to English", () => {
    const w = words("fr-FR");
    expect(w.plural("files", 1)).toBe("1 changed file");
    expect(words("en").plural("files", 1234)).toBe("1,234 changed files");
    expect(w.maybe("state.nope", "fallback")).toBe("fallback");
  });
});

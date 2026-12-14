// The root the Files tab shows (views/root.ts): what the calls, the editor, the watches and the
// backend's notices name at the main checkout and at a worktree.

import { CallError } from "@papote/plugin/view";
import { afterEach, describe, expect, it } from "vitest";
import { atRoot, docId, editorSource, fromWatch, isGone, noticePath, rootFolder, rootKey, setWorktree, watchPath } from "../views/root.ts";

afterEach(() => {
  setWorktree(null);
});

describe("the main checkout", () => {
  it("adds nothing", () => {
    expect(atRoot({ path: "a.txt" })).toEqual({ path: "a.txt" });
    expect([editorSource(), docId("a.txt"), rootFolder(), rootKey()]).toEqual(["editor", "a.txt", "", ""]);
    expect([watchPath("."), watchPath("src"), fromWatch("src/")]).toEqual([".", "src", "src/"]);
  });
});

describe("a worktree", () => {
  it("names the slug in calls, the editor's source and document, and the watches' paths", () => {
    setWorktree("fix-x");
    expect(atRoot({ path: "a.txt" })).toEqual({ path: "a.txt", folder: "fix-x" });
    // A handler name holds no `-`: the backend reads `_` back as `-`.
    expect(editorSource()).toBe("wt.sfix_x.editor");
    // Each segment of a source starts with a letter, a slug may start with a digit.
    expect(editorSource("123-fix")).toBe("wt.s123_fix.editor");
    expect(docId("a.txt")).toBe("wt:fix-x:a.txt");
    expect(rootKey()).toBe("fix-x");
    expect([watchPath("."), watchPath(""), watchPath("src/lib")]).toEqual([".papote/work/fix-x", ".papote/work/fix-x", ".papote/work/fix-x/src/lib"]);
    expect([fromWatch(".papote/work/fix-x"), fromWatch(".papote\\work\\fix-x\\src\\"), fromWatch(".papote/work/fix-xy/src"), fromWatch("src")]).toEqual([
      ".",
      "src",
      null,
      null,
    ]);
  });
});

describe("noticePath", () => {
  it("reads the path of a notice about the root shown only", () => {
    expect(noticePath({ path: "a.txt" })).toBe("a.txt");
    expect(noticePath({ path: "a.txt", folder: "" })).toBe("a.txt");
    // An agent's edit in its worktree: not the file of the same path this view shows.
    expect(noticePath({ path: "a.txt", folder: ".papote/work/fix" })).toBeNull();
    expect(noticePath({ path: 3 })).toBeNull();
    expect(noticePath(null)).toBeNull();
    setWorktree("fix");
    expect(noticePath({ path: "a.txt", folder: ".papote/work/fix" })).toBe("a.txt");
    expect(noticePath({ path: "a.txt" })).toBeNull();
    expect(noticePath({ path: "a.txt", folder: ".papote/work/other" })).toBeNull();
  });
});

describe("isGone", () => {
  it("reads the backend's worktree-gone answer", () => {
    expect(isGone(new Error("worktree-gone: the worktree x is not there"))).toBe(true);
    expect(isGone(new Error("a.txt: not found"))).toBe(false);
    expect(isGone(new CallError(-32000, "failed", { reason: "worktree-gone" }))).toBe(true);
    // A path holding the words is not the answer.
    expect(isGone(new Error("notes/worktree-gone.md: not found"))).toBe(false);
  });
});

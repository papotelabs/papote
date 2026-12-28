import { describe, expect, it } from "vitest";
import { FileTree, ancestors, join } from "../views/tree.ts";

const byName = (a: string, b: string) => a.localeCompare(b, "en", { numeric: true, sensitivity: "base" });

describe("FileTree", () => {
  it("shows the listed root, folders first, in the locale's order", () => {
    const t = new FileTree(byName);
    t.setFolder("", [
      { name: "b.txt", dir: false, size: 3 },
      { name: "src", dir: true },
      { name: "A.md", dir: false },
      { name: "file10", dir: false },
      { name: "file9", dir: false },
    ]);
    expect(t.rows().map((r) => r.key)).toEqual(["src", "A.md", "b.txt", "file9", "file10"]);
    expect(t.rows()[0]).toEqual({ key: "src", name: "src", depth: 0, dir: true, expanded: false, dim: false });
  });

  it("shows a folder's rows under it once open and listed, and hides them when closed", () => {
    const t = new FileTree(byName);
    t.setFolder("", [{ name: "src", dir: true }, { name: "z.rs", dir: false }]);
    t.setOpen("src", true);
    expect(t.rows().map((r) => r.key)).toEqual(["src", "z.rs"]);
    t.setFolder("src", [{ name: "main.rs", dir: false }]);
    expect(t.rows().map((r) => [r.key, r.depth])).toEqual([["src", 0], ["src/main.rs", 1], ["z.rs", 0]]);
    expect(t.rows()[0]?.expanded).toBe(true);
    expect(t.indexOf("src/main.rs")).toBe(1);
    t.setOpen("src", false);
    expect(t.rows().map((r) => r.key)).toEqual(["src", "z.rs"]);
    expect(t.indexOf("src/main.rs")).toBe(-1);
    expect(t.listed("src")).toBe(true);
  });

  it("says what a row is, and the folder a new entry goes in from it", () => {
    const t = new FileTree(byName);
    t.setFolder("", [{ name: "src", dir: true }, { name: "z.rs", dir: false }], 2);
    t.setOpen("src", true);
    t.setFolder("src", [{ name: "main.rs", dir: false }]);
    const more = t.rows().at(-1)?.key ?? "";
    expect(t.row("src/main.rs")?.name).toBe("main.rs");
    expect([t.isEntry("src"), t.isEntry("z.rs"), t.isEntry(more), t.isEntry("nope")]).toEqual([true, true, false, false]);
    expect([t.isFile("src"), t.isFile("z.rs"), t.isFile(more), t.isFile("nope")]).toEqual([false, true, false, false]);
    // A folder takes it; a file gives its own folder, as does a row not shown; none is the workspace folder.
    expect([t.folderAt("src"), t.folderAt("src/main.rs"), t.folderAt("z.rs"), t.folderAt("lib/hidden.rs"), t.folderAt(null)]).toEqual(["src", "src", "", "lib", ""]);
  });

  it("lists the known folders outermost first, and forgets one gone from its parent (the Refresh button)", () => {
    const t = new FileTree(byName);
    t.setFolder("", [{ name: "src", dir: true }, { name: "docs", dir: true }]);
    t.setFolder("src/a", [{ name: "x.rs", dir: false }]);
    t.setFolder("src", [{ name: "a", dir: true }]);
    t.setFolder("docs", []);
    expect(t.listedFolders()).toEqual(["", "src", "docs", "src/a"]);
    expect([t.inParent(""), t.inParent("src"), t.inParent("src/a"), t.inParent("nope")]).toEqual([true, true, true, false]);
    // docs deleted on disk: the root's new listing leaves it out.
    t.setFolder("", [{ name: "src", dir: true }]);
    expect(t.inParent("docs")).toBe(false);
    t.setOpen("src", true);
    t.forget("src");
    expect([t.listed("src"), t.listedFolders()]).toEqual([false, ["", "docs", "src/a"]]);
    expect(t.rows().map((r) => r.key)).toEqual(["src"]);
  });

  it("dims excluded entries and everything inside an excluded folder", () => {
    const t = new FileTree(byName);
    t.setFolder("", [{ name: "node_modules", dir: true, excluded: "exclude" }, { name: "a.log", dir: false, excluded: "gitignore" }, { name: "ok", dir: false }]);
    t.setOpen("node_modules", true);
    t.setFolder("node_modules", [{ name: "x", dir: true }]);
    expect(t.rows().map((r) => [r.key, r.dim])).toEqual([["node_modules", true], ["node_modules/x", true], ["a.log", true], ["ok", false]]);
  });

  it("ends a folder cut short with a row counting the rest", () => {
    const t = new FileTree(byName);
    t.setFolder("", [{ name: "a", dir: false }], 5);
    const more = t.rows()[1];
    expect(more?.more).toBe(5);
    expect(more?.key).not.toContain("/");
  });

  it("orders again when the comparison changes", () => {
    const t = new FileTree(byName);
    t.setFolder("", [{ name: "a", dir: false }, { name: "b", dir: false }]);
    t.setCompare((a, b) => byName(b, a));
    expect(t.rows().map((r) => r.key)).toEqual(["b", "a"]);
  });
});

describe("paths", () => {
  it("joins and lists the folders above a path", () => {
    expect(join("", "a")).toBe("a");
    expect(join("a/b", "c")).toBe("a/b/c");
    expect(ancestors("a/b/c.rs")).toEqual(["a", "a/b"]);
    expect(ancestors("c.rs")).toEqual([]);
  });
});

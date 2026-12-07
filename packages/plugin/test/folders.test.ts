import { describe, expect, it } from "vitest";
import { allFolders, countFolderItems, crumbs, findFolder, folderItems, folderOf, folderPath, folderTree } from "../src/view/folders";
import { flattenTree } from "../src/view/treeModel";

const item = (id: string) => {
  const at = id.lastIndexOf("/");
  return { id, name: id.slice(at + 1), dir: at === -1 ? "" : id.slice(0, at) };
};
const all = [item("auth/Sign in"), item("Home"), item("auth/forms/Reset"), item("auth/Account"), item("docs/2"), item("docs/10")];
const dirOf = (x: { dir: string }) => x.dir;

describe("folder addresses", () => {
  it("writes and reads a folder's path", () => {
    expect(folderPath("")).toEqual([]);
    expect(folderPath("a/b")).toEqual(["~folder", "a", "b"]);
    expect(folderOf(folderPath("a/b"))).toBe("a/b");
    expect(folderOf(["~folder", "", "a", ""])).toBe("a");
    expect(folderOf(["~folder"])).toBe("");
    expect(folderOf([])).toBeNull();
    expect(folderOf(["a", "~folder"])).toBeNull();
  });
});

describe("the folder tree", () => {
  it("files items in folders, folders by name", () => {
    const tree = folderTree(all, dirOf);
    expect(tree.items.map((x) => x.id)).toEqual(["Home"]);
    expect(tree.folders.map((f) => f.name)).toEqual(["auth", "docs"]);
    expect(findFolder(tree, "auth")?.items.map((x) => x.name)).toEqual(["Sign in", "Account"]);
    expect(findFolder(tree, "auth/forms")?.items).toHaveLength(1);
    expect(findFolder(tree, "")).toBe(tree);
    expect(findFolder(tree, "nope")).toBeUndefined();
    expect(allFolders(tree)).toEqual(["auth", "auth/forms", "docs"]);
    expect(countFolderItems(tree)).toBe(6);
    expect(countFolderItems(findFolder(tree, "auth") ?? tree)).toBe(3);
  });

  it("sorts the items when asked, numbers by value", () => {
    const tree = folderTree(all, dirOf, { sortItems: (a, b, compare) => compare(a.name, b.name) });
    expect(findFolder(tree, "auth")?.items.map((x) => x.name)).toEqual(["Account", "Sign in"]);
    expect(findFolder(tree, "docs")?.items.map((x) => x.name)).toEqual(["2", "10"]);
  });

  it("keeps a folder named like an object member apart", () => {
    const tree = folderTree([item("__proto__/a"), item("constructor/b")], dirOf);
    expect(tree.folders.map((f) => f.name)).toEqual(["__proto__", "constructor"]);
    expect(findFolder(tree, "__proto__")?.items).toHaveLength(1);
  });

  it("names the crumbs down to a folder", () => {
    expect(crumbs("")).toEqual([]);
    expect(crumbs("a/b")).toEqual([{ name: "a", path: "a" }, { name: "b", path: "a/b" }]);
  });
});

describe("folder rows for a ui-tree", () => {
  it("gives folders (open on demand) then items", () => {
    const tree = folderTree(all, dirOf);
    const roots = folderItems(
      tree,
      (f) => ({ key: `f:${f.path}`, value: f.name }),
      (x) => ({ key: `i:${x.id}`, value: x.name }),
    );
    expect(flattenTree(roots, () => false).map((r) => r.key)).toEqual(["f:auth", "f:docs", "i:Home"]);
    const rows = flattenTree(roots, (key) => key === "f:auth");
    expect(rows.map((r) => [r.key, r.depth, r.expandable, r.expanded])).toEqual([
      ["f:auth", 0, true, true],
      ["f:auth/forms", 1, true, false],
      ["i:auth/Sign in", 1, false, false],
      ["i:auth/Account", 1, false, false],
      ["f:docs", 0, true, false],
      ["i:Home", 0, false, false],
    ]);
  });
});

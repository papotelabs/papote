import { describe, expect, it } from "vitest";
import { TabList, renameKept } from "../views/tabList.ts";

const list = (...paths: string[]) => {
  const t = new TabList();
  for (const p of paths) t.open(p);
  return t;
};

describe("the open files' tabs", () => {
  it("adds each file after the current one and makes it current; an open file just becomes current", () => {
    const t = list("a.rs", "b.rs");
    expect(t.paths).toEqual(["a.rs", "b.rs"]);
    expect(t.current).toBe("b.rs");
    t.open("a.rs");
    expect(t.paths).toEqual(["a.rs", "b.rs"]);
    expect(t.current).toBe("a.rs");
    t.open("c.rs");
    expect(t.paths).toEqual(["a.rs", "c.rs", "b.rs"]);
    t.setCurrent(null);
    t.open("d.rs");
    expect(t.paths).toEqual(["a.rs", "c.rs", "b.rs", "d.rs"]);
  });

  it("closing the current tab picks the right neighbour, else the left; the last leaves none", () => {
    const t = list("a", "b", "c");
    t.open("b");
    expect(t.close("b")).toBe("c");
    expect(t.close("c")).toBe("a");
    expect(t.close("a")).toBeNull();
    expect(t.paths).toEqual([]);
    expect(t.current).toBeNull();
  });

  it("closing another tab keeps the current one", () => {
    const t = list("a", "b", "c");
    expect(t.close("a")).toBe("c");
    expect(t.current).toBe("c");
    expect(t.close("nope")).toBe("c");
  });

  it("names the others and those to the right", () => {
    const t = list("a", "b", "c");
    expect(t.others("b")).toEqual(["a", "c"]);
    expect(t.rightOf("a")).toEqual(["b", "c"]);
    expect(t.rightOf("c")).toEqual([]);
    expect(t.rightOf("x")).toEqual([]);
  });

  it("moves a tab, kept within the strip", () => {
    const t = list("a", "b", "c");
    t.reorder("a", 2);
    expect(t.paths).toEqual(["b", "c", "a"]);
    t.reorder("a", -4);
    expect(t.paths).toEqual(["a", "b", "c"]);
    t.reorder("x", 1);
    expect(t.paths).toEqual(["a", "b", "c"]);
  });

  it("follows a rename of a file or of a folder above it", () => {
    const t = list("src/a.rs", "src/b.rs", "x.md");
    t.open("src/b.rs");
    t.renamed("src", "lib");
    expect(t.paths).toEqual(["lib/a.rs", "lib/b.rs", "x.md"]);
    expect(t.current).toBe("lib/b.rs");
    t.renamed("x.md", "y.md");
    expect(t.paths).toEqual(["lib/a.rs", "lib/b.rs", "y.md"]);
  });

  it("renames the tabs kept for a root not shown, as the live ones", () => {
    const kept = { paths: ["src/a.rs", "x.md"], current: "src/a.rs" };
    expect(renameKept(kept, "src", "lib")).toEqual({ paths: ["lib/a.rs", "x.md"], current: "lib/a.rs" });
    expect(renameKept({ paths: ["a", "b"], current: null }, "a", "b")).toEqual({ paths: ["b"], current: null });
    expect(kept.paths).toEqual(["src/a.rs", "x.md"]);
  });

  it("a rename onto a file already open keeps one tab", () => {
    const t = list("a", "b");
    t.renamed("a", "b");
    expect(t.paths).toEqual(["b"]);
    expect(t.current).toBe("b");
  });

  it("adds the folder to the label only where two open files share a name", () => {
    const t = list("src/mod.rs", "lib/mod.rs", "README.md", "mod.rs");
    expect(t.folderShown("src/mod.rs")).toBe("src");
    expect(t.folderShown("lib/mod.rs")).toBe("lib");
    expect(t.folderShown("mod.rs")).toBe("");
    expect(t.folderShown("README.md")).toBeNull();
  });
});

describe("the tabs of a root not shown", () => {
  it("are kept as they were, and come back as they were", () => {
    const t = list("a.rs", "b.rs");
    t.setCurrent("a.rs");
    const kept = t.keep();
    t.restore(undefined);
    expect([t.paths, t.current]).toEqual([[], null]);
    t.open("c.rs");
    t.restore(kept);
    expect([t.paths, t.current]).toEqual([["a.rs", "b.rs"], "a.rs"]);
    // The copy kept is the root's own: a later change of the strip leaves it.
    t.open("d.rs");
    expect(kept.paths).toEqual(["a.rs", "b.rs"]);
  });
});

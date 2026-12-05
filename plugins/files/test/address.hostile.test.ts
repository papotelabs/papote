// The Files tab's address and paths are read from a URL, a `file:` link and other tabs: text a
// person or a page chose. These are what a hostile one would try: lines that overflow, hints of
// the wrong shape, prototype names, path prefixes that look alike, huge and odd names.

import { describe, expect, it } from "vitest";
import { dirOf, hasHint, iconOf, moved, nameOf, parseLines, readAddress, segmentsOf, within } from "../views/address.ts";
import { ancestors, FileTree, join } from "../views/tree.ts";
import { ViewMemory, restoreSteps, textKey } from "../views/viewState.ts";

const PROTOTYPE_NAMES = ["constructor", "__proto__", "toString", "hasOwnProperty", "valueOf"];

describe("parseLines refuses what is not a line range", () => {
  it.each(["", " ", "0", "-1", "1-", "-", "5-3", "1.5", "1e3", "0x10", "1-2-3", "+4", "１２", "١٢", "99999999999", "1-99999999999", "1\n2", "line 4"])(
    "reads %j as none",
    (text) => {
      expect(parseLines(text)).toBeUndefined();
    },
  );

  it("reads the plain forms, with spaces round them", () => {
    expect(parseLines("16")).toEqual({ from: 16, to: 16 });
    expect(parseLines(" 16-17 ")).toEqual({ from: 16, to: 17 });
    expect(parseLines("999999999")).toEqual({ from: 999999999, to: 999999999 });
  });

  it("takes a very long digit string in linear time", () => {
    const started = performance.now();
    expect(parseLines("1".repeat(200_000))).toBeUndefined();
    expect(parseLines(`${"1".repeat(100_000)}-${"2".repeat(100_000)}`)).toBeUndefined();
    expect(performance.now() - started).toBeLessThan(500);
  });
});

describe("readAddress reads a context of any shape", () => {
  it.each([
    [{}],
    [{ path: null, query: null }],
    [{ path: "a/b", query: "line=3" }],
    [{ path: { 0: "a" }, query: [] }],
    [{ path: 42, query: 42 }],
    [{ path: [null, undefined, 3, {}, [], ""], query: { line: 3, find: ["x"], search: {}, do: 5, view: null } }],
  ])("answers an address for %j without throwing", (context) => {
    const a = readAddress(context as Record<string, unknown>);
    expect(typeof a.path).toBe("string");
    expect(a.line).toBeUndefined();
    expect(a.find).toBeUndefined();
    expect(a.search).toBeUndefined();
    expect(a.command).toBeUndefined();
    expect(a.view).toBeUndefined();
  });

  it("keeps only the text segments of the path, in order", () => {
    expect(readAddress({ path: ["src", 3, "", "main.rs", null] }).path).toBe("src/main.rs");
  });

  it("does not interpret `..` or an absolute path: the backend refuses those", () => {
    // The tab asks the backend for the file; `workspace::normalize` is the wall (a Rust test holds it).
    expect(readAddress({ path: ["..", "..", "etc", "passwd"] }).path).toBe("../../etc/passwd");
    expect(readAddress({ path: ["C:", "Windows"] }).path).toBe("C:/Windows");
  });

  it("does not take a prototype name for a command or a view", () => {
    for (const name of PROTOTYPE_NAMES) {
      expect(readAddress({ query: { do: name, view: name } })).toEqual({ path: "" });
    }
  });

  it("keeps control and bidirectional characters in find and search as plain text", () => {
    const nasty = "a\u0000b\u202ec\u2066d\u2069\r\n";
    const a = readAddress({ query: { find: nasty, search: nasty } });
    expect(a.find).toBe(nasty);
    expect(a.search).toBe(nasty);
    expect(hasHint(a)).toBe(true);
  });

  it("has no hint for an empty address", () => {
    expect(hasHint(readAddress({ query: { line: "0", do: "format-disk", view: "pdf" } }))).toBe(false);
  });
});

describe("path helpers do not take a path with the same start for a path inside", () => {
  it("within needs a whole segment", () => {
    expect(within("ab/c", "a")).toBe(false);
    expect(within("a/c", "a")).toBe(true);
    expect(within("a", "a")).toBe(true);
    expect(within("a", "a/b")).toBe(false);
    expect(within("a/", "a")).toBe(true);
  });

  it("moved only renames what is at or under the old path", () => {
    expect(moved("ab/c", "a", "z")).toBe("ab/c");
    expect(moved("a/c", "a", "z")).toBe("z/c");
    expect(moved("a", "a", "z/y")).toBe("z/y");
    expect(moved("a", "a", "a/b")).toBe("a/b");
  });

  it("splits names that are long, empty or odd", () => {
    const long = "x".repeat(10_000);
    expect(nameOf(`d/${long}`)).toBe(long);
    expect(dirOf(`d/e/${long}`)).toBe("d/e");
    expect(dirOf("")).toBe("");
    expect(nameOf("")).toBe("");
    expect(segmentsOf("//a///b//")).toEqual(["a", "b"]);
    expect(segmentsOf("a/../b")).toEqual(["a", "..", "b"]);
    expect(segmentsOf("a\u202eb/c\u0000d")).toEqual(["a\u202eb", "c\u0000d"]);
    expect(join("", "a")).toBe("a");
    expect(join("a", long)).toBe(`a/${long}`);
    expect(ancestors("a")).toEqual([]);
    expect(ancestors("a/b/c")).toEqual(["a", "a/b"]);
    expect(ancestors("")).toEqual([]);
  });
});

describe("iconOf answers a name the shell draws, whatever the extension", () => {
  it.each(PROTOTYPE_NAMES)("does not read the extension .%s from Object's prototype", (name) => {
    expect(iconOf(`file.${name}`, false)).toBe("file");
  });

  it("looks at the file's own extension, not a dot in a folder name", () => {
    expect(iconOf("v1.2/readme", false)).toBe("file");
    expect(iconOf("src/MAIN.RS", false)).toBe("file-code");
    expect(iconOf(".gitignore", false)).toBe("file");
    expect(iconOf("a.", false)).toBe("file");
    expect(iconOf("anything.rs", true)).toBe("folder");
  });
});

describe("the file tree holds odd names without confusing them", () => {
  const compare = (a: string, b: string) => a.localeCompare(b);

  it("keeps a folder named like a prototype member apart from the others", () => {
    const tree = new FileTree(compare);
    tree.setFolder("", PROTOTYPE_NAMES.map((name) => ({ name, dir: true })));
    for (const name of PROTOTYPE_NAMES) tree.setOpen(name, true);
    expect(tree.listed("constructor")).toBe(false);
    tree.setFolder("__proto__", [{ name: "x", dir: false }]);
    expect(tree.listed("__proto__")).toBe(true);
    expect(tree.listed("toString")).toBe(false);
    expect(tree.rows().map((r) => r.key)).toContain("__proto__/x");
    expect(({} as Record<string, unknown>).x).toBeUndefined();
  });

  it("does not draw a file named like the `more` row's key as that row", () => {
    const tree = new FileTree(compare);
    tree.setFolder("", [{ name: "\u0000more", dir: false }], 3);
    const rows = tree.rows();
    expect(rows).toHaveLength(2);
    expect(rows.filter((r) => r.more !== undefined)).toHaveLength(1);
  });

  it("lists a very wide folder in order", () => {
    const tree = new FileTree(compare);
    const entries = Array.from({ length: 20_000 }, (_, i) => ({ name: `f${String(i).padStart(5, "0")}`, dir: i % 7 === 0 }));
    tree.setFolder("", entries.reverse());
    const rows = tree.rows();
    expect(rows).toHaveLength(20_000);
    expect(rows[0]?.dir).toBe(true);
    expect(rows.at(-1)?.dir).toBe(false);
  });
});

describe("the remembered place of a file survives hostile input", () => {
  it("textKey takes lone surrogates, NULs and a huge text", () => {
    expect(textKey("\ud800")).toMatch(/^1:/);
    expect(textKey("a\u0000b")).toMatch(/^3:/);
    const big = "x".repeat(3_000_000);
    const started = performance.now();
    expect(textKey(big)).toMatch(/^3000000:/);
    expect(performance.now() - started).toBeLessThan(1000);
    expect(textKey("ab")).not.toBe(textKey("ba"));
  });

  it("ViewMemory refuses scrolls and selections that are not finite numbers", () => {
    const memory = new ViewMemory();
    memory.scrolled("a", Number.NaN, 0);
    memory.scrolled("a", Number.POSITIVE_INFINITY, 0);
    memory.scrolled("a", "3", 0);
    memory.selected("a", { line: Number.NaN, col: 1 }, { line: 1, col: 1 });
    memory.selected("a", null, undefined);
    memory.selected("a", { line: 1, col: "x" }, { line: 1, col: 1 });
    memory.renderedScrolled("a", "k", { block: Number.NaN });
    memory.renderedScrolled("a", "k", null);
    memory.renderedScrolled("a", "k", "string");
    expect(memory.get("a")).toBeUndefined();
  });

  it("ViewMemory keeps a rename that moves a folder into itself consistent", () => {
    const memory = new ViewMemory();
    memory.scrolled("a/x", 5, 0);
    memory.scrolled("ab/x", 7, 0);
    memory.renamed("a", "a/b");
    expect(memory.get("a/b/x")?.first).toBe(5);
    expect(memory.get("a/x")).toBeUndefined();
    expect(memory.get("ab/x")?.first).toBe(7);
  });

  it("restoreSteps clamps a place far past the file, and gives none for an empty one", () => {
    expect(restoreSteps({ first: 1e12, top: 1e12 }, 10)).toEqual([{ name: "reveal", args: { line: 10, align: "nearest", cursor: false } }]);
    expect(restoreSteps({ first: 5 }, 0)).toEqual([]);
    expect(restoreSteps({ first: 5 }, Number.NaN)).toEqual([]);
    const [select] = restoreSteps({ anchor: { line: -9, col: -4 }, head: { line: 1e9, col: 1e9 } }, 3);
    expect(select).toEqual({ name: "select", args: { anchor: { line: 1, col: 0 }, head: { line: 3, col: 1e9 }, focus: false, scroll: false } });
  });
});

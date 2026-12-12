import { describe, expect, it } from "vitest";
import { dirOf, hasHint, iconOf, moved, nameOf, parseLines, readAddress, segmentsOf, within } from "../views/address.ts";

describe("the tab's address", () => {
  it("reads the open file and the one-off hints", () => {
    const a = readAddress({ tab: "files", path: ["server", "src", "restart.rs"], query: { line: "16-17", find: "rest", other: "x" } });
    expect(a).toEqual({ path: "server/src/restart.rs", line: { from: 16, to: 17 }, find: "rest" });
    expect(hasHint(a)).toBe(true);
    expect(readAddress({ path: [], query: { search: "todo" } })).toEqual({ path: "", search: "todo" });
    expect(hasHint(readAddress({ path: ["a"] }))).toBe(false);
  });

  it("reads a command hint, only one of Files' commands", () => {
    const a = readAddress({ tab: "files", path: [], query: { do: "quick-open" } });
    expect(a).toEqual({ path: "", command: "quick-open" });
    expect(hasHint(a)).toBe(true);
    expect(readAddress({ path: [], query: { do: "rename" } })).toEqual({ path: "" });
    expect(readAddress({ path: [], query: { do: "" } })).toEqual({ path: "" });
  });

  it("picks a file's icon by its extension, as the backend does", () => {
    expect([iconOf("a/b.JSON", false), iconOf("logo.png", false), iconOf("src/main.rs", false), iconOf("README.md", false)]).toEqual(["file-json", "image", "file-code", "file-text"]);
    expect([iconOf("Makefile", false), iconOf("a.d/b", false), iconOf("src", true)]).toEqual(["file", "file", "folder"]);
  });

  it("keeps only a well-formed line range", () => {
    expect(parseLines("12")).toEqual({ from: 12, to: 12 });
    expect(parseLines("9-3")).toBeUndefined();
    expect(parseLines("0")).toBeUndefined();
    expect(parseLines("a-b")).toBeUndefined();
    expect(readAddress({ path: ["a"], query: { line: "x" } })).toEqual({ path: "a" });
  });

  it("takes paths apart and follows a move", () => {
    expect([dirOf("a/b/c.rs"), dirOf("c.rs"), nameOf("a/b/c.rs")]).toEqual(["a/b", "", "c.rs"]);
    expect(segmentsOf("a//b/")).toEqual(["a", "b"]);
    expect([within("src/a.rs", "src"), within("srcx/a.rs", "src"), within("src", "src")]).toEqual([true, false, true]);
    expect(moved("src/m/a.rs", "src", "lib")).toBe("lib/m/a.rs");
    expect(moved("other/a.rs", "src", "lib")).toBe("other/a.rs");
  });
});

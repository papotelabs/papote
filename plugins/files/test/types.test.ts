import { describe, expect, it } from "vitest";
import { isAction, isFileInfo, isFolderInfo, isFound, isListing, isSearchFile, isSearchRun } from "../shared/types.ts";

describe("answer checks", () => {
  it("accepts a listing and refuses one of another shape", () => {
    expect(isListing({ path: "", entries: [{ name: "a", dir: false, size: 1 }, { name: "b", dir: true, excluded: "exclude" }] })).toBe(true);
    expect(isListing({ path: "", entries: [], more: 3 })).toBe(true);
    expect(isListing({ path: "", entries: [{ name: "a/b", dir: false }] })).toBe(false);
    expect(isListing({ path: "", entries: [{ name: "a", dir: false, excluded: "other" }] })).toBe(false);
    expect(isListing({ entries: [] })).toBe(false);
    expect(isListing(null)).toBe(false);
  });

  it("accepts a file's info, a folder's, and refuses another shape", () => {
    expect(isFileInfo({ path: "a", size: 1, binary: true, type: "PNG image", tooLarge: false, maxOpenMB: 10 })).toBe(true);
    expect(isFileInfo({ path: "a", size: -1, binary: false, tooLarge: false, maxOpenMB: 10 })).toBe(false);
    // `tooLarge`, which the backend still sends, is not read: with or without it.
    expect(isFileInfo({ path: "a", size: 1, binary: false, maxOpenMB: 10 })).toBe(true);
    expect(isFileInfo({ path: "a", size: 1, binary: false, tooLarge: true, maxOpenMB: 10 })).toBe(true);
    expect(isFileInfo({ path: "a", size: 1, binary: false })).toBe(false);
    expect(isFolderInfo({ path: "src", dir: true })).toBe(true);
    expect(isFolderInfo({ path: "src", dir: false })).toBe(false);
  });

  it("checks quick open's and search's answers", () => {
    expect(isFound({ files: [{ path: "a.rs" }, { path: "b.rs", line: 3 }], total: 2 })).toBe(true);
    expect(isFound({ files: [{ path: "/etc/x" }], total: 1 })).toBe(false);
    expect(isSearchRun({ files: [{ path: "a.rs", count: 2 }], matches: 2, skipped: {}, note: "x" })).toBe(true);
    expect(isSearchRun({ files: [{ path: "a.rs" }], matches: 2 })).toBe(false);
    expect(isSearchFile({ path: "a.rs", version: "v", total: 3, matches: [{ line: 1, text: "x" }], more: 2 })).toBe(true);
    expect(isSearchFile({ path: "a.rs", binary: true })).toBe(false);
  });

  it("takes searchedWith as a string only", () => {
    const base = { files: [{ path: "a.rs", count: 1 }], matches: 1 };
    expect(isSearchRun({ ...base, searchedWith: "rg" })).toBe(true);
    expect(isSearchRun({ ...base, searchedWith: "files (without rg: x)" })).toBe(true);
    for (const searchedWith of [1, true, null, {}, ["rg"]]) expect(isSearchRun({ ...base, searchedWith })).toBe(false);
  });

  it("knows the actions the backend relays, and only those", () => {
    expect(isAction({ action: "rename", path: "a.rs", dir: false })).toBe(true);
    expect(isAction({ action: "quick-open" })).toBe(true);
    expect(isAction({ action: "delete", path: "a.rs", dir: false })).toBe(true);
    expect(isAction({ action: "erase", path: "a.rs" })).toBe(false);
    expect(isAction({ action: "open", path: 3 })).toBe(false);
  });
});

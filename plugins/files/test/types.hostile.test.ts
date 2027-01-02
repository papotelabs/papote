// The backend's answers are checked by the guards of shared/types.ts before the view draws them.
// A broken or hostile backend (or a plugin answering in its place) sends what the types forbid:
// these are the shapes the guards must refuse, and the ones they must still take.

import { describe, expect, it } from "vitest";
import { MAX_IMAGE_BYTES, MAX_PDF_BYTES } from "@papote/plugin";
import { isAction, isEntry, isFileInfo, isFolderInfo, isFound, isImageTooLarge, isListing, isPdfTooLarge, isPreviewable, isSearchFile, isSearchRun, isShownPdf, type FileInfo } from "../shared/types.ts";
import { autoSaveOf } from "../views/autoSave.ts";
import { SearchResults } from "../views/searchModel.ts";

const NOT_OBJECTS: unknown[] = [undefined, null, 0, 1, "", "x", true, false, [], [{}], () => ({}), Symbol("s"), 10n];

describe("every guard refuses what is not an object", () => {
  const guards = { isEntry, isListing, isFileInfo, isFolderInfo, isFound, isSearchRun, isSearchFile, isAction };
  for (const [name, guard] of Object.entries(guards)) {
    it(`${name} refuses ${NOT_OBJECTS.length} non-objects and an empty object`, () => {
      for (const value of NOT_OBJECTS) expect(guard(value)).toBe(false);
      expect(guard({})).toBe(false);
    });
  }
});

describe("isEntry", () => {
  const base = { name: "a.txt", dir: false };

  it("takes a plain file and a plain folder", () => {
    expect(isEntry(base)).toBe(true);
    expect(isEntry({ name: "src", dir: true, size: 0, excluded: "gitignore" })).toBe(true);
  });

  it.each(["", "a/b", "/", "/etc", "a/"])("refuses the name %j: a name is one segment", (name) => {
    expect(isEntry({ ...base, name })).toBe(false);
  });

  it.each([-1, 1.5, Number.NaN, Number.POSITIVE_INFINITY, "3", null, [], {}])("refuses the size %j", (size) => {
    expect(isEntry({ ...base, size })).toBe(false);
  });

  it.each(["", "Exclude", "excluded", "__proto__", 1, null])("refuses the mark %j", (excluded) => {
    expect(isEntry({ ...base, excluded })).toBe(false);
  });

  it("refuses a dir that is not a boolean", () => {
    expect(isEntry({ ...base, dir: "true" })).toBe(false);
    expect(isEntry({ ...base, dir: 1 })).toBe(false);
  });

  it("takes names with control and bidirectional characters as text, and very long names", () => {
    expect(isEntry({ ...base, name: "a\u0000b\u202Etxt.exe" })).toBe(true);
    expect(isEntry({ ...base, name: "x".repeat(1_000_000) })).toBe(true);
  });

  it("is not fooled by an own `__proto__` key, which JSON.parse makes", () => {
    const parsed = JSON.parse('{"__proto__": {"name": "x", "dir": true}}');
    expect(isEntry(parsed)).toBe(false);
  });
});

describe("isListing", () => {
  it("refuses a list with one bad entry among many", () => {
    const entries = Array.from({ length: 5000 }, (_, i) => ({ name: `f${i}`, dir: false }));
    expect(isListing({ path: "", entries })).toBe(true);
    expect(isListing({ path: "", entries: [...entries, { name: "a/b", dir: false }] })).toBe(false);
    expect(isListing({ path: "", entries: [...entries, null] })).toBe(false);
  });

  it("refuses a `more` that is not a count, and entries that are not a list", () => {
    expect(isListing({ path: "", entries: [], more: -1 })).toBe(false);
    expect(isListing({ path: "", entries: [], more: "3" })).toBe(false);
    expect(isListing({ path: "", entries: { length: 0 } })).toBe(false);
    expect(isListing({ path: 3, entries: [] })).toBe(false);
  });
});

describe("isFileInfo and isFolderInfo", () => {
  const info = { path: "a", size: 3, binary: false, maxOpenMB: 5 };

  it("take the well formed answers", () => {
    expect(isFileInfo(info)).toBe(true);
    expect(isFolderInfo({ path: "a", dir: true })).toBe(true);
  });

  it.each([{ size: -1 }, { size: 0.5 }, { binary: "no" }, { maxOpenMB: Number.NaN }, { type: 3 }, { path: null }])("refuse %j", (patch) => {
    expect(isFileInfo({ ...info, ...patch })).toBe(false);
  });

  const image = { path: "a.png", size: 3, binary: true, type: "PNG image", maxOpenMB: 5, image: true, mime: "image/png", version: "0123456789ab" };

  it("take an image's fields, and an older backend's answer without them", () => {
    expect(isFileInfo(image)).toBe(true);
    expect(isFileInfo({ ...image, mime: "image/svg+xml", binary: false })).toBe(true);
    const { version: _, ...big } = image;
    expect(isFileInfo(big)).toBe(true);
  });

  it.each([
    { image: "yes" },
    { image: 1 },
    { image: false },
    { image: undefined },
    { mime: "image/bmp" },
    { mime: "text/html" },
    { mime: "IMAGE/PNG" },
    { mime: "image/svg+xml;charset=utf-8" },
    { mime: ["image/png"] },
    { version: "" },
    { version: "../../etc" },
    { version: "ABCDEF" },
    { version: "a".repeat(65) },
    { version: 12 },
  ])("refuse the image patch %j", (patch) => {
    expect(isFileInfo({ ...image, ...patch })).toBe(false);
  });

  it("previews an image within the cap with its version only", () => {
    expect(isPreviewable(image as FileInfo)).toBe(true);
    expect(isPreviewable({ ...image, size: MAX_IMAGE_BYTES } as FileInfo)).toBe(true);
    expect(isPreviewable({ ...image, size: MAX_IMAGE_BYTES + 1 } as FileInfo)).toBe(false);
    expect(isImageTooLarge({ ...image, size: MAX_IMAGE_BYTES + 1 } as FileInfo)).toBe(true);
    expect(isPreviewable({ ...image, version: undefined } as FileInfo)).toBe(false);
    expect(isPreviewable({ path: "a", size: 1, binary: true, maxOpenMB: 5 })).toBe(false);
    expect(isImageTooLarge({ path: "a", size: MAX_IMAGE_BYTES + 1, binary: true, maxOpenMB: 5 })).toBe(false);
  });

  const pdf = { path: "a.pdf", size: 3, binary: true, type: "PDF document", maxOpenMB: 5, pdf: true, version: "0123456789ab" };

  it.each([{ pdf: "yes" }, { pdf: 1 }, { pdf: null }])("refuse the PDF patch %j", (patch) => {
    expect(isFileInfo(pdf)).toBe(true);
    expect(isFileInfo({ ...pdf, ...patch })).toBe(false);
  });

  it("shows a PDF within the cap with its version only", () => {
    expect(isShownPdf(pdf as FileInfo)).toBe(true);
    expect(isShownPdf({ ...pdf, size: MAX_PDF_BYTES } as FileInfo)).toBe(true);
    expect(isShownPdf({ ...pdf, size: MAX_PDF_BYTES + 1 } as FileInfo)).toBe(false);
    expect(isPdfTooLarge({ ...pdf, size: MAX_PDF_BYTES + 1 } as FileInfo)).toBe(true);
    expect(isShownPdf({ ...pdf, version: undefined } as FileInfo)).toBe(false);
    expect(isShownPdf({ ...pdf, pdf: false } as FileInfo)).toBe(false);
    expect(isPdfTooLarge({ path: "a", size: MAX_PDF_BYTES + 1, binary: true, maxOpenMB: 5 })).toBe(false);
  });

  it("takes a folder answer for a folder only when dir is exactly true", () => {
    expect(isFolderInfo({ path: "a", dir: 1 })).toBe(false);
    expect(isFolderInfo({ path: "a", dir: "true" })).toBe(false);
    expect(isFolderInfo({ path: "a" })).toBe(false);
  });
});

describe("isFound, isSearchRun and isSearchFile", () => {
  it("refuse an absolute path or an empty one in a file list", () => {
    for (const path of ["", "/etc/passwd", 3, null]) {
      expect(isFound({ total: 1, files: [{ path }] })).toBe(false);
      expect(isSearchRun({ matches: 1, files: [{ path, count: 1 }] })).toBe(false);
    }
  });

  it("refuse counts that are not whole numbers", () => {
    for (const total of [-1, 1.2, Number.NaN, "1", null]) expect(isFound({ total, files: [] })).toBe(false);
    for (const count of [-1, 1.2, Number.NaN, "1"]) expect(isSearchRun({ matches: 0, files: [{ path: "a", count }] })).toBe(false);
  });

  it("refuse a match with a line that is not a count or a text that is not a string", () => {
    const file = { path: "a", total: 1, matches: [{ line: 1, text: "x" }] };
    expect(isSearchFile(file)).toBe(true);
    expect(isSearchFile({ ...file, matches: [{ line: 0.5, text: "x" }] })).toBe(false);
    expect(isSearchFile({ ...file, matches: [{ line: 1, text: 5 }] })).toBe(false);
    expect(isSearchFile({ ...file, matches: [{ line: 1 }] })).toBe(false);
  });

  it("take a line's ranges only as pairs of counts, and a line without them", () => {
    const file = (ranges: unknown) => ({ path: "a", total: 1, matches: [{ line: 1, text: "xy", ranges }] });
    expect(isSearchFile(file(undefined))).toBe(true);
    expect(isSearchFile(file([]))).toBe(true);
    // Order and bounds are the row's to check: a pair past the text is still a pair.
    expect(isSearchFile(file([[0, 1], [5, 99]]))).toBe(true);
    for (const bad of [null, "0,1", [[0]], [[0, 1, 2]], [[-1, 1]], [[0, 1.5]], [["0", 1]], [null], { 0: [0, 1] }]) {
      expect(isSearchFile(file(bad))).toBe(false);
    }
  });

  it("walk a very long list without a stack overflow", () => {
    const files = Array.from({ length: 200_000 }, (_, i) => ({ path: `f${i}`, count: 1 }));
    expect(isSearchRun({ matches: files.length, files })).toBe(true);
  });
});

describe("isAction", () => {
  it("takes the actions the manifest names, with or without a path", () => {
    expect(isAction({ action: "open", path: "a" })).toBe(true);
    expect(isAction({ action: "tab-save" })).toBe(true);
  });

  it.each(["constructor", "__proto__", "toString", "hasOwnProperty", "OPEN", " open", "open ", "rm -rf", ""])("refuses the action %j", (action) => {
    expect(isAction({ action })).toBe(false);
  });

  it("refuses an action that is not text, and a path that is not text", () => {
    expect(isAction({ action: ["open"] })).toBe(false);
    expect(isAction({ action: { toString: () => "open" } })).toBe(false);
    expect(isAction({ action: "open", path: 3 })).toBe(false);
    expect(isAction({ action: "open", path: null })).toBe(false);
  });
});

describe("autoSaveOf reads an `editor.options` answer", () => {
  it("takes the three modes and a delay of whole milliseconds", () => {
    expect(autoSaveOf({ autoSave: "afterDelay", autoSaveDelayMs: 500 })).toEqual({ autoSave: "afterDelay", autoSaveDelayMs: 500 });
    expect(autoSaveOf({ autoSave: "off", autoSaveDelayMs: 0 })).toEqual({ autoSave: "off", autoSaveDelayMs: 0 });
  });

  it.each([
    undefined,
    null,
    "off",
    7,
    [],
    {},
    { autoSave: "off" },
    { autoSave: "always", autoSaveDelayMs: 1 },
    { autoSave: "constructor", autoSaveDelayMs: 1 },
    { autoSave: "off", autoSaveDelayMs: -1 },
    { autoSave: "off", autoSaveDelayMs: 1.5 },
    { autoSave: "off", autoSaveDelayMs: Number.NaN },
    { autoSave: "off", autoSaveDelayMs: Number.POSITIVE_INFINITY },
    { autoSave: "off", autoSaveDelayMs: "100" },
  ])("is none for %j", (value) => {
    expect(autoSaveOf(value)).toBeNull();
  });
});

describe("SearchResults holds hostile paths and counts apart", () => {
  it("gives every row of legal file names its own key", () => {
    // A NUL cannot be in a file name, so it separates a path from a line or from `more`.
    const results = new SearchResults();
    const names = ["a", "a more", "a/more", "a:1", "a\\more", "a\u202E1", "more", "1"];
    results.set(names.map((path) => ({ path, count: 2 })));
    for (const path of names) {
      results.setOpen(path, true);
      results.setLines(path, [{ line: 1, text: "x" }, { line: 2, text: "y" }], 4);
    }
    const keys = results.rows().map((r) => r.key);
    expect(keys).toHaveLength(names.length * 4);
    expect(new Set(keys).size).toBe(keys.length);
  });

  it("forgets everything when new counts come", () => {
    const results = new SearchResults();
    results.set([{ path: "a", count: 1 }]);
    results.setOpen("a", true);
    results.setLines("a", [{ line: 1, text: "x" }]);
    results.set([{ path: "a", count: 1 }]);
    expect(results.listed("a")).toBe(false);
    expect(results.rows()).toHaveLength(1);
  });

  it("answers an unknown or prototype row key with nothing", () => {
    const results = new SearchResults();
    results.set([{ path: "a", count: 1 }]);
    for (const key of ["constructor", "__proto__", "", "a\u0000", "a\u00001"]) expect(results.row(key)).toBeUndefined();
  });

  it("lists a very large result in order", () => {
    const results = new SearchResults();
    results.set(Array.from({ length: 50_000 }, (_, i) => ({ path: `f${i}`, count: i })));
    expect(results.rows()).toHaveLength(50_000);
    expect(results.rows()[49_999]?.count).toBe(49_999);
  });
});

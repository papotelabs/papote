import { describe, expect, it } from "vitest";
import { ReferenceResults, placeKey, readReferences } from "../views/referencesModel.ts";

describe("ReferenceResults", () => {
  it("groups places by file in the order given, lines ascending, every file open", () => {
    const r = new ReferenceResults();
    r.set("run", [
      { path: "b.rs", line: 9, text: "  run(x);" },
      { path: "a.rs", line: 5, col: 4, text: "fn run() {}" },
      { path: "b.rs", line: 2 },
    ]);
    expect(r.count).toBe(3);
    expect(r.files).toBe(2);
    expect(r.rows().map((x) => [x.key, x.depth, x.count, x.label])).toEqual([
      ["b.rs", 0, 2, "b.rs"],
      [placeKey("b.rs", 2), 1, undefined, ""],
      [placeKey("b.rs", 9), 1, undefined, "run(x);"],
      ["a.rs", 0, 1, "a.rs"],
      [placeKey("a.rs", 5, 4), 1, undefined, "fn run() {}"],
    ]);
    expect(r.row(placeKey("a.rs", 5, 4))).toMatchObject({ path: "a.rs", line: 5, col: 4 });
  });

  it("closes and reopens a file, and opens all again with new results", () => {
    const r = new ReferenceResults();
    r.set("x", [{ path: "a.rs", line: 1 }, { path: "b.rs", line: 1 }]);
    r.setOpen("a.rs", false);
    expect(r.rows().map((x) => x.key)).toEqual(["a.rs", "b.rs", placeKey("b.rs", 1)]);
    r.setOpen("a.rs", true);
    expect(r.rows()).toHaveLength(4);
    r.setOpen("a.rs", false);
    r.set("y", [{ path: "a.rs", line: 3 }]);
    expect(r.word).toBe("y");
    expect(r.rows()).toHaveLength(2);
  });

  it("is empty with no places", () => {
    const r = new ReferenceResults();
    r.set("z", []);
    expect(r.rows()).toEqual([]);
    expect(r.count).toBe(0);
  });
});

describe("readReferences", () => {
  it("reads the event's payload and leaves out malformed places", () => {
    const read = readReferences({
      path: "a.rs", line: 1, col: 0, word: "run",
      items: [{ path: "a.rs", line: 2, col: 1, text: "t", plugin: "ra" }, { path: "", line: 1 }, { path: "b.rs", line: 0 }, { path: "b.rs", line: 3, col: -1 }, null, "x"],
    });
    expect(read).toEqual({ word: "run", items: [{ path: "a.rs", line: 2, col: 1, text: "t" }] });
  });

  it("refuses what is not an event, and takes a missing word as none", () => {
    expect(readReferences(null)).toBeNull();
    expect(readReferences({ items: "no" })).toBeNull();
    expect(readReferences({ items: [] })).toEqual({ word: "", items: [] });
  });
});

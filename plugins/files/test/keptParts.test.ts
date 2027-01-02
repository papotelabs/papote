// The parts of the Files tab's kept state that need no worker: the per-root file map and `keep`
// names (views/keptFiles.ts), and each reader of a kept value, which answers undefined for anything
// it does not know, and bounds what it takes (views/*.ts).

import { describe, expect, it } from "vitest";
import { readPathDraft } from "../views/dialogs.ts";
import { KEPT_FOLDERS, keepKept, readTreeKept, reopenKept } from "../views/explorerParts.ts";
import { FileMap, keepName, memoryMap } from "../views/keptFiles.ts";
import { readMode } from "../views/markdown.ts";
import { KEPT_PLACES, PlaceHistory, readTrail } from "../views/placeHistory.ts";
import { RECENT_MAX, Recents, readRecents, readSearchOptions } from "../views/searchState.ts";
import { readViewState } from "../views/viewState.ts";

describe("FileMap", () => {
  it("keeps each root's files apart in one map, follows renames there and forgets a root gone", () => {
    const map = memoryMap<number>();
    const files = new FileMap(map);
    files.set("src/a.ts", 1);
    files.showRoot("fix-x");
    expect(files.get("src/a.ts")).toBeUndefined();
    files.set("src/a.ts", 2);
    files.renamed("src", "lib", "");
    expect(files.get("src/a.ts")).toBe(2);
    files.showRoot("");
    expect([files.get("src/a.ts"), files.get("lib/a.ts")]).toEqual([undefined, 1]);
    files.forgetRoot("fix-x");
    expect(map.ids()).toEqual([":lib/a.ts"]);
    files.delete("lib/a.ts");
    expect(map.ids()).toEqual([]);
  });

  it("drops what its keep says no to", () => {
    const map = memoryMap<number>();
    map.set("a", 1);
    map.set("b", 2);
    map.prune((id) => id === "b");
    expect(map.ids()).toEqual(["b"]);
  });
});

describe("keepName", () => {
  it("is the prefix and the id, or a fingerprint when too long or odd", () => {
    expect(keepName("pdf:", "docs/a.pdf")).toBe("pdf:docs/a.pdf");
    const long = keepName("pdf:", "d/".repeat(120));
    expect(long.length).toBeLessThanOrEqual(200);
    expect(long.startsWith("pdf:#")).toBe(true);
    expect(keepName("x:", "a\u0007b")).toMatch(/^x:#3:/);
  });
});

describe("the readers of kept values", () => {
  it("take a file's place, and nothing else", () => {
    expect(readViewState({ first: 3, anchor: { line: 1, col: 0 }, head: { line: 2, col: 1 }, rendered: { block: 1, top: 2, key: "k", anchor: "a" } })).toEqual({
      first: 3, top: 0, anchor: { line: 1, col: 0 }, head: { line: 2, col: 1 }, rendered: { block: 1, top: 2, key: "k", anchor: "a" },
    });
    expect([readViewState(null), readViewState([]), readViewState({ first: "x" }), readViewState({ rendered: { block: 1 } })]).toEqual([undefined, undefined, undefined, undefined]);
  });

  it("take a mode, options, recent searches", () => {
    expect([readMode("text"), readMode("rendered"), readMode("x")]).toEqual(["text", "rendered", undefined]);
    expect([readSearchOptions({ caseSensitive: true, regex: false }), readSearchOptions({ regex: 1 }), readSearchOptions(null)]).toEqual([{ caseSensitive: true, regex: false }, undefined, undefined]);
    expect(readRecents(["a", "a", " ", 3, "x".repeat(600), "b", "c", "d", "e", "f"])).toEqual(["a", "b", "c", "d", "e"].slice(0, RECENT_MAX));
    expect([readRecents([]), readRecents("a")]).toEqual([undefined, undefined]);
  });

  it("take a path dialog's draft, never a rename of nothing", () => {
    const draft = { kind: "new-folder", root: "", subject: "", value: "src/x" };
    expect(readPathDraft(draft)).toEqual(draft);
    expect([readPathDraft({ ...draft, kind: "delete" }), readPathDraft({ ...draft, kind: "rename" }), readPathDraft({ ...draft, value: "x".repeat(3000) }), readPathDraft(null)]).toEqual([undefined, undefined, undefined, undefined]);
  });

  it("take a tree's open folders, bounded, and its selected row", () => {
    expect(readTreeKept({ open: ["a", "a", "", 3, "b"], selected: "a/x" })).toEqual({ open: ["a", "b"], selected: "a/x" });
    expect(readTreeKept({ open: Array.from({ length: KEPT_FOLDERS + 9 }, (_, i) => `f${String(i)}`) })?.open).toHaveLength(KEPT_FOLDERS);
    expect([readTreeKept({ open: [] }), readTreeKept({ open: "a" }), readTreeKept(null)]).toEqual([undefined, undefined, undefined]);
  });

  it("take a trail, where the person is kept within it", () => {
    const places = [{ path: "a", line: 1, col: 0 }, { path: "b", line: 4, col: 2 }, { path: "", line: 1, col: 0 }, { path: "c", line: 0, col: 0 }];
    expect(readTrail({ root: "", places, at: 9 })).toEqual({ root: "", places: places.slice(0, 2), at: 1 });
    expect(readTrail({ root: "", places, at: "x" })?.at).toBe(1);
    expect([readTrail({ root: "", places: [] }), readTrail({ places }), readTrail(null)]).toEqual([undefined, undefined, undefined]);
  });
});

describe("the trail kept", () => {
  it("keeps the newest places with where the person is, and comes back from them", () => {
    let told = 0;
    const h = new PlaceHistory(() => { told += 1; });
    for (let i = 0; i < KEPT_PLACES + 10; i++) h.visit(`f${String(i)}`);
    h.move("back");
    const trail = h.kept("fix-x");
    expect(trail?.places).toHaveLength(KEPT_PLACES);
    expect(trail?.at).toBe(KEPT_PLACES - 2);
    expect(told).toBe(KEPT_PLACES + 11);
    const again = new PlaceHistory();
    if (trail) again.restore(trail);
    expect(again.current?.path).toBe(`f${String(KEPT_PLACES + 8)}`);
    expect(new PlaceHistory().kept("")).toBeNull();
  });
});

describe("the tree kept", () => {
  it("reopens the folders kept outermost first, skips one gone, and finds the row selected", async () => {
    const open = new Set<string>();
    const listed: string[] = [];
    const tree = {
      inParent: (d: string) => d !== "gone",
      isOpen: (d: string) => open.has(d),
      setOpen: (d: string, o: boolean) => { if (o) open.add(d); else open.delete(d); },
      isEntry: (k: string) => k === "a/b/x",
    };
    const list = (d: string) => { listed.push(d); return d === "a/bad" ? Promise.reject(new Error("no")) : Promise.resolve(); };
    const selected = await reopenKept(tree, { open: ["a/b", "gone", "a", "a/bad", "c/d"], selected: "a/b/x" }, list, () => false);
    expect([listed, [...open], selected]).toEqual([["a", "a/b", "a/bad"], ["a", "a/b"], "a/b/x"]);
    expect(await reopenKept(tree, { open: ["a"] }, list, () => true)).toBeNull();
    expect(await reopenKept(tree, undefined, list, () => false)).toBeNull();
  });

  it("writes only what changed, and removes a root with nothing open", () => {
    const store = new Map<string, unknown>();
    const trees = { get: () => undefined, set: (r: string, v: unknown) => { store.set(r, v); }, delete: (r: string) => { store.delete(r); } };
    const json = keepKept(trees, "", ["", "a"], null, "");
    expect(store.get("")).toEqual({ open: ["a"] });
    store.clear();
    expect(keepKept(trees, "", ["", "a"], null, json)).toBe(json);
    expect(store.size).toBe(0);
    store.set("", 1);
    keepKept(trees, "", [""], null, json);
    expect(store.has("")).toBe(false);
  });
});

describe("Recents in a store", () => {
  it("reads and writes each root's list through it", () => {
    const kept = new Map<string, string[]>();
    const r = new Recents({ get: (root) => kept.get(root), set: (root, list) => { kept.set(root, list); } });
    r.add("", "a");
    r.add("", "b");
    r.add("", "x".repeat(600));
    expect([kept.get(""), r.of("w")]).toEqual([["b", "a"], []]);
  });
});

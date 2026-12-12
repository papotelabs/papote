// The pure rules behind the shared widgets (Listbox, SelectList, VirtualList, Rail, Splitter,
// FileDialog, the drag ghost), when their input is hostile: empty and huge lists, indices
// out of range or not numbers, labels with bidi and control characters, markup and long text,
// duplicate keys, and a key held down. The components themselves need a DOM, which the
// shell's tests do not have; these are the rules they call.

import { describe, expect, it } from "vitest";
import { gapAt } from "../src/ui/lib/dragGhost";
import { choosable, joinPath, pickOf, relativeTo, splitPath } from "../src/ui/lib/fileBrowse";
import { applyMove, dropTarget, focusTarget, groupSlices, pageOf, pageWindow, stepTarget } from "../src/ui/lib/listOrder";
import { listboxRuns } from "../src/ui/lib/listboxLook";
import { moveIndex, splitterKey, typeaheadIndex } from "../src/ui/lib/roving";
import { suggestionKey } from "../src/ui/lib/suggestionKeys";
import { MAX_ROWS, countOf, drawnIndexes, moveFocus, parentIndex, scrollTopFor, selectionAfter, typeaheadAmong, windowOf } from "../src/ui/lib/virtual";

// Labels a list may be asked to hold: right-to-left overrides, zero-width and control characters,
// markup, a lone surrogate, combining marks, and a very long one.
const HOSTILE_LABELS = [
  "\u202Eevil.txt",
  "a\u200Bb\u0000c\u001Bd",
  "<img src=x onerror=alert(1)>",
  "\uD800 lone",
  "e\u0301\u0301\u0301",
  "x".repeat(100_000),
  "",
  "   ",
];

describe("roving: moveIndex", () => {
  it("moves nowhere in an empty list, for every key", () => {
    for (const key of ["ArrowDown", "ArrowUp", "ArrowLeft", "ArrowRight", "Home", "End"]) {
      expect(moveIndex(0, -1, key, "vertical")).toBeNull();
      expect(moveIndex(0, 0, key, "horizontal")).toBeNull();
    }
  });

  it("lands inside the list whatever index it starts from", () => {
    for (const from of [-1, -5, -1e9, 7, 1e9, Number.MAX_SAFE_INTEGER]) {
      for (const key of ["ArrowDown", "ArrowUp"]) {
        const to = moveIndex(5, from, key, "vertical");
        expect(to).not.toBeNull();
        expect(to).toBeGreaterThanOrEqual(0);
        expect(to).toBeLessThan(5);
      }
    }
  });

  it("does not answer a position that is not a number", () => {
    for (const from of [Number.NaN, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY]) {
      const to = moveIndex(5, from, "ArrowDown", "vertical");
      expect(to === null || (Number.isInteger(to) && to >= 0 && to < 5)).toBe(true);
    }
  });

  it("finds the one enabled item of 10 000, and none when all are disabled", () => {
    expect(moveIndex(10_000, 0, "ArrowDown", "vertical", (i) => i === 9_999)).toBe(9_999);
    expect(moveIndex(10_000, 5_000, "End", "vertical", (i) => i === 0)).toBe(0);
    expect(moveIndex(10_000, 3, "ArrowDown", "vertical", () => false)).toBeNull();
    expect(moveIndex(10_000, 3, "Home", "vertical", () => false)).toBeNull();
  });

  it("goes round a list held down: count presses are back where it began", () => {
    let at = 2;
    for (let n = 0; n < 7; n += 1) at = moveIndex(7, at, "ArrowDown", "vertical") ?? -99;
    expect(at).toBe(2);
    for (let n = 0; n < 7_000; n += 1) at = moveIndex(7, at, "ArrowUp", "vertical") ?? -99;
    expect(at).toBe(2);
  });

  it("mirrors the arrows in a right-to-left strip and ignores the cross axis", () => {
    expect(moveIndex(3, 1, "ArrowRight", "horizontal", () => true, true)).toBe(0);
    expect(moveIndex(3, 1, "ArrowLeft", "horizontal", () => true, true)).toBe(2);
    expect(moveIndex(3, 1, "ArrowDown", "horizontal")).toBeNull();
    expect(moveIndex(3, 1, "ArrowLeft", "vertical")).toBeNull();
  });

  it("matches the loop it replaced on every in-range start", () => {
    // The oracle is the first version: a loop that wraps its own counter.
    const old = (count: number, from: number, key: string, enabled: (i: number) => boolean): number | null => {
      let start: number;
      let step: number;
      switch (key) {
        case "ArrowDown": start = from + 1; step = 1; break;
        case "ArrowUp": start = from < 0 ? count - 1 : from - 1; step = -1; break;
        case "Home": start = 0; step = 1; break;
        case "End": start = count - 1; step = -1; break;
        default: return null;
      }
      const wraps = key === "ArrowDown" || key === "ArrowUp";
      for (let n = 0, i = start; n < count; n += 1, i += step) {
        if (wraps) i = (i + count) % count;
        else if (i < 0 || i >= count) return null;
        if (enabled(i)) return i;
      }
      return null;
    };
    for (let count = 0; count <= 6; count += 1) {
      for (let mask = 0; mask < 1 << count; mask += 1) {
        const enabled = (i: number) => (mask & (1 << i)) !== 0;
        for (let from = -1; from < count; from += 1) {
          for (const key of ["ArrowDown", "ArrowUp", "Home", "End", "x"]) {
            expect(moveIndex(count, from, key, "vertical", enabled)).toBe(old(count, from, key, enabled));
          }
        }
      }
    }
  });
});

describe("roving: typeaheadIndex", () => {
  it("never reads typed text as a pattern", () => {
    const labels = ["(a", "[b", "a.c", "\\d", ".*"];
    expect(typeaheadIndex(labels, -1, "(")).toBe(0);
    expect(typeaheadIndex(labels, -1, "[")).toBe(1);
    expect(typeaheadIndex(labels, -1, ".*")).toBe(4);
    expect(typeaheadIndex(labels, -1, "\\")).toBe(3);
  });

  it("survives hostile labels and finds nothing for an empty word", () => {
    for (const typed of ["a", "<", "\u202E", "\uD800", "x".repeat(10)]) {
      const hit = typeaheadIndex(HOSTILE_LABELS, -1, typed);
      expect(hit === null || (hit >= 0 && hit < HOSTILE_LABELS.length)).toBe(true);
    }
    expect(typeaheadIndex(HOSTILE_LABELS, -1, "")).toBeNull();
    expect(typeaheadIndex([], 0, "a")).toBeNull();
  });
});

describe("roving: splitterKey", () => {
  const range = { value: 50, min: 0, max: 100, step: 5 };
  it("stays inside the range under a key held down", () => {
    let value = range.value;
    for (let n = 0; n < 1_000; n += 1) {
      const next = splitterKey({ ...range, value }, { key: "ArrowRight", shiftKey: n % 2 === 0 }, "vertical", "before");
      if (next !== null) value = next;
      expect(value).toBeGreaterThanOrEqual(0);
      expect(value).toBeLessThanOrEqual(100);
    }
    expect(value).toBe(100);
  });

  it("answers null for keys that are not the bar's, and mirrors in right-to-left", () => {
    expect(splitterKey(range, { key: "a", shiftKey: false }, "vertical", "before")).toBeNull();
    expect(splitterKey(range, { key: "ArrowUp", shiftKey: false }, "vertical", "before")).toBeNull();
    expect(splitterKey(range, { key: "ArrowLeft", shiftKey: false }, "vertical", "before", true)).toBe(55);
    expect(splitterKey(range, { key: "ArrowLeft", shiftKey: false }, "vertical", "before", false)).toBe(45);
    expect(splitterKey(range, { key: "ArrowDown", shiftKey: false }, "horizontal", "after")).toBe(45);
    expect(splitterKey(range, { key: "ArrowUp", shiftKey: false }, "horizontal", "after")).toBe(55);
  });
});

describe("virtual: windows, counts and focus", () => {
  it("draws nothing for an empty list and bounds what a huge one draws", () => {
    expect(windowOf(0, 600, 28, 0)).toEqual({ first: 0, last: 0, from: 0, to: 0 });
    const win = windowOf(1e12, 600, 28, MAX_ROWS);
    expect(win.last).toBeLessThanOrEqual(MAX_ROWS);
    expect(drawnIndexes(win, MAX_ROWS).length).toBeLessThan(100);
    const middle = windowOf(14_000 * 28, 600, 28, 10_000);
    expect(drawnIndexes(middle, 10_000).length).toBeLessThan(100);
  });

  it("copes with a viewport or scroll that is not a sane number", () => {
    for (const [top, view, row] of [[-100, 600, 28], [0, 0, 28], [0, -5, 28], [10, 600, 0], [10, 600, -1]] as const) {
      const win = windowOf(top, view, row, 100);
      expect(win.first).toBeGreaterThanOrEqual(0);
      expect(win.last).toBeLessThanOrEqual(100);
      expect(win.from).toBeLessThanOrEqual(win.first);
    }
    const nan = windowOf(Number.NaN, 600, 28, 100);
    expect(drawnIndexes(nan, 100).every((i) => Number.isInteger(i) && i >= 0 && i < 100)).toBe(true);
  });

  it("reads a row count as a whole number in range, and anything else as none", () => {
    expect(countOf(10_000)).toBe(10_000);
    expect(countOf(MAX_ROWS * 10)).toBe(MAX_ROWS);
    for (const bad of [Number.NaN, Number.POSITIVE_INFINITY, -1, 0, 1.5, "10", null, undefined, {}, [3]]) expect(countOf(bad)).toBe(0);
  });

  it("keeps focus in range whatever the start, the key or the page size", () => {
    for (const from of [-1, -1e9, 0, 9_999, 1e9]) {
      for (const key of ["ArrowDown", "ArrowUp", "Home", "End", "PageDown", "PageUp"]) {
        for (const page of [0, 1, 20, -3, 1e9]) {
          const to = moveFocus(key, from, 10_000, page);
          expect(to).not.toBeNull();
          expect(to).toBeGreaterThanOrEqual(0);
          expect(to).toBeLessThanOrEqual(9_999);
        }
      }
    }
    expect(moveFocus("ArrowDown", 0, 0, 10)).toBeNull();
    expect(moveFocus("ArrowDown", 0, -4, 10)).toBeNull();
    expect(moveFocus("a", 0, 10, 10)).toBeNull();
  });

  it("walks a 10 000-row list held on ArrowDown to its end and stays there", () => {
    let at = -1;
    for (let n = 0; n < 12_000; n += 1) at = moveFocus("ArrowDown", at, 10_000, 20) ?? at;
    expect(at).toBe(9_999);
  });

  it("finds the parent of a row only through rows it holds", () => {
    const depths = [0, 1, 2, 1, 2, 2];
    const at = (i: number) => depths[i];
    expect(parentIndex(5, at)).toBe(3);
    expect(parentIndex(2, at)).toBe(1);
    expect(parentIndex(0, at)).toBeNull();
    expect(parentIndex(99, at)).toBeNull();
    expect(parentIndex(-1, at)).toBeNull();
    expect(parentIndex(5, (i) => (i === 4 ? undefined : depths[i]))).toBeNull();
    expect(parentIndex(3, () => Number.NaN)).toBeNull();
  });

  it("scrolls to a row that does not exist without answering NaN", () => {
    for (const index of [-5, 0, 1e9]) {
      for (const align of ["start", "center", "nearest"] as const) {
        const top = scrollTopFor(index, align, 100, 600, 28);
        expect(top === null || (Number.isFinite(top) && top >= 0)).toBe(true);
      }
    }
  });

  it("keeps a selection of duplicate and missing keys finite", () => {
    const keys = ["a", "a", "b", undefined, "a"];
    const keyAt = (i: number) => keys[i];
    const range = selectionAfter({ selected: ["a"], anchor: 0, index: 4, key: "a", ctrl: false, shift: true, multiselect: true, keyAt });
    expect(range.selected).toEqual(["a", "a", "b", "a"]);
    const added = selectionAfter({ selected: ["a"], anchor: 0, index: 4, key: "a", ctrl: true, shift: true, multiselect: true, keyAt });
    expect(added.selected).toEqual(["a", "b"]);
    const single = selectionAfter({ selected: ["x"], anchor: null, index: 3, key: "z", ctrl: true, shift: true, multiselect: false, keyAt });
    expect(single).toEqual({ selected: ["z"], anchor: 3 });
    const noAnchor = selectionAfter({ selected: [], anchor: null, index: 2, key: "b", ctrl: false, shift: true, multiselect: true, keyAt });
    expect(noAnchor).toEqual({ selected: ["b"], anchor: 2 });
  });

  it("selects the range of 10 000 rows at once", () => {
    const keyAt = (i: number) => `k${String(i)}`;
    const out = selectionAfter({ selected: [], anchor: 0, index: 9_999, key: "k9999", ctrl: false, shift: true, multiselect: true, keyAt });
    expect(out.selected).toHaveLength(10_000);
  });

  it("types ahead through hostile labels and held rows out of range", () => {
    const label = (i: number) => HOSTILE_LABELS[i] ?? "";
    const held = [0, 1, 2, 3, 4, 5, 6, 7, 99, -1, 2, 2];
    for (const typed of ["a", "<", "\u202E", "x", " "]) {
      const hit = typeaheadAmong(held, 3, typed, label);
      expect(hit === null || held.includes(hit)).toBe(true);
    }
    expect(typeaheadAmong([], 0, "a", label)).toBeNull();
    expect(typeaheadAmong(held, 0, "", label)).toBeNull();
    // Accents and case are folded, and the search wraps past the end.
    const names = ["Éclair", "apple", "Zebra"];
    expect(typeaheadAmong([0, 1, 2], 2, "ec", (i) => names[i] ?? "")).toBe(0);
  });
});

describe("listOrder: pages, slices and moves", () => {
  it("clamps a page that is not a number", () => {
    for (const page of [Number.NaN, -3, 1e9, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY, 1.7]) {
      const win = pageWindow(10_000, 50, page);
      expect(Number.isInteger(win.page)).toBe(true);
      expect(win.page).toBeGreaterThanOrEqual(0);
      expect(win.page).toBeLessThan(win.count);
      expect(win.to - win.from).toBeLessThanOrEqual(50);
    }
  });

  it("shows everything for a page size that is none, zero or negative, and an empty list has one page", () => {
    for (const size of [undefined, 0, -5]) expect(pageWindow(100, size, 3)).toEqual({ page: 0, count: 1, from: 0, to: 100 });
    expect(pageWindow(0, 50, 0)).toEqual({ page: 0, count: 1, from: 0, to: 0 });
    expect(pageOf(-5, 10)).toBe(0);
    expect(pageOf(25, 10)).toBe(2);
    expect(pageOf(25, 0)).toBe(0);
  });

  it("slices groups by the page, with empty groups and a page past the end", () => {
    const win = pageWindow(7, 3, 1);
    expect(groupSlices([2, 0, 5], win)).toEqual([[2, 2], [0, 0], [1, 4]]);
    expect(groupSlices([], win)).toEqual([]);
    const past = { page: 9, count: 3, from: 100, to: 110 };
    expect(groupSlices([4, 4], past)).toEqual([[4, 4], [4, 4]]);
  });

  it("focuses within the page, and does not page past either end", () => {
    const win = pageWindow(100, 10, 3);
    expect(focusTarget("PageDown", 39, win, 100, 5)).toBe(40);
    expect(focusTarget("PageUp", 30, win, 100, 5)).toBe(29);
    const last = pageWindow(100, 10, 9);
    expect(focusTarget("PageDown", 99, last, 100, 5)).toBe(99);
    const first = pageWindow(100, 10, 0);
    expect(focusTarget("PageUp", 0, first, 100, 5)).toBe(0);
    expect(focusTarget("a", 5, first, 100, 5)).toBeNull();
    // A row outside the page counts as none focused: the first of the page.
    expect(focusTarget("ArrowDown", 5000, first, 100, 5)).toBe(0);
  });

  it("moves keys that are duplicated, absent or in no group without losing the others", () => {
    const groups = [["a", "b", "c"], ["d"]];
    expect(applyMove(groups, ["b", "b"], { group: 0, index: 2, before: null })).toEqual([["a", "c", "b", "b"], ["d"]]);
    expect(applyMove(groups, ["zz"], { group: 1, index: 0, before: null })).toEqual([["a", "b", "c"], ["zz", "d"]]);
    expect(applyMove(groups, ["a"], { group: 9, index: 0, before: null })).toEqual([["b", "c"], ["d"]]);
    expect(applyMove([], [], { group: 0, index: 0, before: null })).toEqual([]);
  });

  it("refuses a drop on itself, on an unknown row, across groups when not allowed, and one that changes nothing", () => {
    const groups = [["a", "b", "c"], ["d"]];
    expect(dropTarget(groups, ["a"], "a", "after", false)).toBeNull();
    expect(dropTarget(groups, [], "a", "after", false)).toBeNull();
    expect(dropTarget(groups, ["a"], "nope", "after", true)).toBeNull();
    expect(dropTarget(groups, ["a"], "d", "before", false)).toBeNull();
    expect(dropTarget(groups, ["a"], "d", "before", true)).toEqual({ group: 1, index: 0, before: "d" });
    expect(dropTarget(groups, ["a"], "b", "before", false)).toBeNull();
    expect(dropTarget(groups, ["a"], "b", "after", false)).toEqual({ group: 0, index: 1, before: "c" });
  });

  it("steps a 10 000-item list one place and leaves the ends and unknown keys where they are", () => {
    const keys = Array.from({ length: 10_000 }, (_, i) => `k${String(i)}`);
    expect(stepTarget([keys], ["k0"], -1, false)).toBeNull();
    expect(stepTarget([keys], ["k9999"], 1, false)).toBeNull();
    expect(stepTarget([keys], ["k5000"], 1, false)).toEqual({ group: 0, index: 5_001, before: "k5002" });
    expect(stepTarget([keys], ["nope"], 1, false)).toBeNull();
    expect(stepTarget([keys], [], 1, false)).toBeNull();
  });
});

describe("listbox runs and suggestion keys", () => {
  it("gives one run for no headings, none for no options, and one per change of group in 10 000", () => {
    expect(listboxRuns([], [{ key: "a", label: "A" }])).toEqual([]);
    expect(listboxRuns(["a", "b"], [])).toEqual([{ heading: undefined, start: 0, end: 2 }]);
    const groups = Array.from({ length: 10_000 }, (_, i) => (i % 2 === 0 ? "a" : "b"));
    expect(listboxRuns(groups, [{ key: "a", label: "A" }])).toHaveLength(10_000);
  });

  it("takes the first heading of a key two headings share, and names no heading for a group it lacks", () => {
    const runs = listboxRuns(["a", "a", undefined, "zz"], [{ key: "a", label: "first" }, { key: "a", label: "second" }]);
    expect(runs.map((r) => [r.heading?.label, r.start, r.end])).toEqual([["first", 0, 2], [undefined, 2, 3], [undefined, 3, 4]]);
  });

  it("wraps the arrows and ignores an active item out of range", () => {
    expect(suggestionKey("ArrowDown", 0, -1)).toBeNull();
    expect(suggestionKey("Escape", 0, -1)).toBeNull();
    expect(suggestionKey("ArrowDown", 3, 2)).toEqual({ kind: "move", to: 0 });
    expect(suggestionKey("ArrowUp", 3, 0)).toEqual({ kind: "move", to: 2 });
    expect(suggestionKey("ArrowUp", 3, 99)).toEqual({ kind: "move", to: 2 });
    expect(suggestionKey("ArrowDown", 3, -50)).toEqual({ kind: "move", to: 0 });
    expect(suggestionKey("Enter", 3, 3)).toBeNull();
    expect(suggestionKey("Enter", 3, -1)).toBeNull();
    expect(suggestionKey("Enter", 3, 1)).toEqual({ kind: "pick", index: 1 });
    expect(suggestionKey("Tab", 3, 1)).toBeNull();
    let at = -1;
    for (let n = 0; n < 9_999; n += 1) {
      const action = suggestionKey("ArrowDown", 3, at);
      at = action?.kind === "move" ? action.to : at;
    }
    expect(at).toBe(2);
  });
});

describe("fileBrowse: hostile paths", () => {
  it("splits paths with control characters, repeated separators and no root without throwing", () => {
    for (const path of ["", "\u0000", "a\u0000b/c", "//", "///a//b///", "C:", "C:\\", "\\\\", "\\\\server", "\\\\server\\share\\", "\u202Efdp.exe", "x/".repeat(50_000)]) {
      const { root, parts } = splitPath(path);
      expect(typeof root).toBe("string");
      expect(parts.every((p) => p !== "")).toBe(true);
    }
    expect(splitPath("/a//b").parts).toEqual(["a", "b"]);
    expect(splitPath("//a//b").parts).toEqual([]);
    expect(splitPath("x/".repeat(50_000)).parts).toHaveLength(50_000);
  });

  it("finds a path under a folder only by whole names, ignoring case on Windows only", () => {
    expect(relativeTo("C:\\Work", "c:/work/Src/main.rs")).toBe("Src/main.rs");
    expect(relativeTo("C:\\Work", "C:\\Workshop\\a")).toBeNull();
    expect(relativeTo("C:\\Work", "D:\\Work\\a")).toBeNull();
    expect(relativeTo("C:\\Work", "C:\\")).toBeNull();
    expect(relativeTo("C:\\Work", "C:\\Work")).toBe("");
    expect(relativeTo("/srv/Work", "/srv/work/a")).toBeNull();
    expect(relativeTo("/srv/work", "/srv/work/a/b")).toBe("a/b");
    expect(relativeTo("", "/a")).toBeNull();
    expect(relativeTo("work", "work/a")).toBeNull();
    expect(relativeTo("\\\\srv\\share\\d", "//SRV/Share/D/f.txt")).toBe("f.txt");
    // A dot-dot is resolved first: one that climbs out of the folder is outside it (the core refuses
    // a stored `..`, wiki: File selector), one that comes back in is inside.
    expect(relativeTo("/srv/work", "/srv/work/../etc")).toBeNull();
    expect(relativeTo("/srv/work", "/srv/other/../work/a")).toBe("a");
  });

  it("joins a name to a folder with the folder's own separator, whatever the name holds", () => {
    expect(joinPath("C:\\a", "b")).toBe("C:\\a\\b");
    expect(joinPath("/a", "<b>\u202E")).toBe("/a/<b>\u202E");
  });

  it("picks by mode and says why not", () => {
    const folder = { name: "src", kind: "folder", size: undefined, modified: undefined } as const;
    const file = { name: "a.RS", kind: "file", size: 1, modified: undefined } as const;
    const odd = { name: "link", kind: "other", size: undefined, modified: undefined } as const;
    const base = { folder: "/w", access: "write" } as const;
    const rules = { mode: "file", extensions: ["rs"], writable: false } as const;
    expect(pickOf({ ...base, highlighted: file }, rules)).toEqual({ ok: true, path: "/w/a.RS", kind: "file" });
    expect(pickOf({ ...base, highlighted: null }, rules)).toEqual({ ok: false, why: "need-file" });
    expect(pickOf({ ...base, highlighted: folder }, rules)).toEqual({ ok: false, why: "need-file" });
    expect(pickOf({ ...base, highlighted: odd }, { ...rules, mode: "any" })).toEqual({ ok: false, why: "cannot" });
    expect(pickOf({ ...base, highlighted: null }, { ...rules, mode: "any" })).toEqual({ ok: false, why: "need-entry" });
    expect(pickOf({ ...base, highlighted: file }, { ...rules, extensions: ["txt"] })).toEqual({ ok: false, why: "cannot" });
    expect(pickOf({ ...base, highlighted: null }, { ...rules, mode: "folder" })).toEqual({ ok: true, path: "/w", kind: "folder" });
    expect(pickOf({ ...base, folder: "", highlighted: null }, { ...rules, mode: "folder" })).toEqual({ ok: false, why: "none" });
    expect(pickOf({ ...base, highlighted: folder }, { ...rules, mode: "folder" })).toEqual({ ok: true, path: "/w/src", kind: "folder" });
    expect(pickOf({ folder: "/w", access: "read", highlighted: file }, { ...rules, writable: true })).toEqual({ ok: false, why: "read-only" });
    expect(pickOf({ ...base, highlighted: file }, { ...rules, accept: () => "<b>no</b>" })).toEqual({ ok: false, why: { custom: "<b>no</b>" } });
  });

  it("does not choose an entry whose name is garbled, whatever the mode", () => {
    for (const name of ["bad\uFFFDname", "\uFFFD", "ok\uFFFD"]) {
      expect(choosable({ name, kind: "file", size: 1, modified: undefined }, "any", [])).toBe(false);
    }
  });
});

describe("dragGhost: gapAt", () => {
  const box = (left: number, top: number, width: number, height: number) =>
    ({ getBoundingClientRect: () => ({ left, top, width, height, right: left + width, bottom: top + height }) }) as unknown as HTMLElement;

  // The first version, with its nested ternaries: the oracle.
  const old = (row: HTMLElement, side: "before" | "after", rows: readonly HTMLElement[], across: boolean): number => {
    const r = row.getBoundingClientRect();
    const edge = across ? (side === "before" ? r.left : r.right) : side === "before" ? r.top : r.bottom;
    const next = rows[rows.indexOf(row) + (side === "before" ? -1 : 1)]?.getBoundingClientRect();
    if (!next) return edge;
    const facing = across ? (side === "before" ? next.right : next.left) : side === "before" ? next.bottom : next.top;
    const near = side === "before" ? facing <= edge && edge - facing < r[across ? "width" : "height"] : facing >= edge && facing - edge < r[across ? "width" : "height"];
    return near ? (edge + facing) / 2 : edge;
  };

  it("is the middle of the gap to a neighbour on the same line, else the row's own edge", () => {
    const rows = [box(0, 0, 100, 20), box(0, 24, 100, 20), box(0, 200, 100, 20)];
    expect(gapAt(rows[1] as HTMLElement, "before", rows, false)).toBe(22);
    expect(gapAt(rows[1] as HTMLElement, "after", rows, false)).toBe(44);
    expect(gapAt(rows[0] as HTMLElement, "before", rows, false)).toBe(0);
    expect(gapAt(rows[2] as HTMLElement, "after", rows, false)).toBe(220);
  });

  it("agrees with the first version over a grid of rows, overlaps and wraps, on both axes", () => {
    const sizes = [0, 10, 40];
    const gaps = [-30, -5, 0, 4, 60];
    for (const across of [false, true]) {
      for (const side of ["before", "after"] as const) {
        for (const w of sizes) {
          for (const gap of gaps) {
            for (const jump of [0, 500]) {
              const a = box(0, 0, w, w);
              const b = across ? box(w + gap, jump, w, w) : box(jump, w + gap, w, w);
              const c = across ? box(-w - gap, -jump, w, w) : box(-jump, -w - gap, w, w);
              const rows = [c, a, b];
              expect(gapAt(a, side, rows, across)).toBe(old(a, side, rows, across));
              expect(gapAt(b, side, rows, across)).toBe(old(b, side, rows, across));
            }
          }
        }
      }
    }
  });

  it("answers the edge for a row that is not in the list", () => {
    const stray = box(5, 7, 10, 10);
    expect(gapAt(stray, "after", [box(0, 0, 1, 1)], false)).toBe(17);
    expect(gapAt(stray, "before", [], true)).toBe(5);
  });
});

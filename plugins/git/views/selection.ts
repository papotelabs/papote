// The Changes tree's selection (wiki: Remote rendering, Virtual lists; UI component guidelines,
// Selection), without the view: which files are selected after a click or a key, and which rows a
// menu acts on. The shell's `ui-tree` does the gestures (`multiselect`) and shows its own guess at
// once; this decides what stays, and the view sets it back.
//
// Only a file's row is ever selected: a group or a folder stands for the files beneath it.
// - A click selects one file; on a group or a folder it opens or closes it and selects nothing new.
// - Ctrl+click (⌘ on macOS: the shell sends both as `ctrl`) takes a file into or out of the
//   selection; on a group or a folder, every file beneath it (out when all of them were in), and it
//   is opened, with the folders in it, so that what is selected shows.
// - Shift+click selects the files from the anchor (the row last clicked without Shift) to the row,
//   Ctrl+Shift adds them to the selection; on a group or a folder, also every file beneath it.
//   A closed folder inside the range is passed over: its files do not show.
// - The keyboard's arrows, Shift+arrows and Ctrl+Space do the same from the focused row, except
//   that Shift onto a folder takes only the files between: arrowing past a folder opens nothing.
// The anchor is kept by key, so a folder opened above it, or a new answer of the backend, does not
// move the range's start as the shell's own index would.

import type { SelectPayload } from "@papote/plugin/view";
import { filesUnder, keysToShow, type TreeRow } from "./changeTree.ts";

/** The files selected (their rows' keys, in the tree's order once pruned) and where a Shift range starts. */
export interface Selection {
  keys: string[];
  anchor: string | null;
}

/** What a `select` leaves: the selection, and the groups and folders to open so that it shows. */
export interface Selected extends Selection {
  show: string[];
}

/** The part of a `select` this reads; a held modifier is `true`, anything else is not held. */
export interface Gesture {
  key: string;
  via: SelectPayload["via"];
  mods: Partial<SelectPayload["mods"]>;
  /** The shell's own start of a Shift range, an index: used when the view's anchor no longer shows. */
  anchor?: number;
}

const union = (a: readonly string[], b: readonly string[]): string[] => [...new Set([...a, ...b])];

/** Where a Shift range starts: the anchor's row if it shows, else the shell's index, else the row itself. */
function rangeStart(sel: Selection, p: Gesture, rows: readonly TreeRow[], at: number): number {
  const own = sel.anchor === null ? -1 : rows.findIndex((r) => r.key === sel.anchor);
  if (own >= 0) return own;
  return p.anchor !== undefined && Number.isInteger(p.anchor) && rows[p.anchor] !== undefined ? p.anchor : at;
}

/** The selection after a Shift gesture `p` on the row at `at`: the files from the anchor to it (added to the selection with `ctrl`). */
function afterRange(sel: Selection, p: Gesture, rows: readonly TreeRow[], at: number, ctrl: boolean): Selected {
  const row = rows[at] as TreeRow;
  const from = rangeStart(sel, p, rows, at);
  const between = rows.slice(Math.min(from, at), Math.max(from, at) + 1).filter((r) => r.kind === "file").map((r) => r.key);
  // A click on a folder means the folder: all of it. Arrowing onto one does not.
  const whole = row.kind !== "file" && p.via === "click";
  const taken = whole ? union(between, filesUnder(row)) : between;
  return { keys: ctrl ? union(sel.keys, taken) : taken, anchor: rows[from]?.key ?? row.key, show: whole ? keysToShow(row) : [] };
}

/** The selection after the gesture `p` on a row of `rows`; a row that is not there changes nothing. */
export function afterSelect(sel: Selection, p: Gesture, rows: readonly TreeRow[]): Selected {
  const at = rows.findIndex((r) => r.key === p.key);
  const row = rows[at];
  if (row === undefined) return { keys: [...sel.keys], anchor: sel.anchor, show: [] };
  const under = filesUnder(row);
  const ctrl = p.mods.ctrl === true;
  if (p.mods.shift === true) return afterRange(sel, p, rows, at, ctrl);
  if (ctrl) {
    const all = under.every((k) => sel.keys.includes(k));
    if (all) return { keys: sel.keys.filter((k) => !under.includes(k)), anchor: row.key, show: [] };
    return { keys: union(sel.keys, under), anchor: row.key, show: row.kind === "file" ? [] : keysToShow(row) };
  }
  if (row.kind === "file") return { keys: [row.key], anchor: row.key, show: [] };
  // A click opens or closes it, and what is selected stays; a key or a right-click moved onto a row that selects nothing.
  return { keys: p.via === "click" ? [...sel.keys] : [], anchor: row.key, show: [] };
}

/** The keys of every file row shown: what Ctrl+A selects. */
export function allFiles(rows: readonly TreeRow[]): string[] {
  return rows.filter((r) => r.kind === "file").map((r) => r.key);
}

/** `keys` without the files that do not show (gone, or in a closed folder), in the tree's order. */
export function prune(keys: readonly string[], rows: readonly TreeRow[]): string[] {
  const set = new Set(keys);
  return allFiles(rows).filter((k) => set.has(k));
}

/** Escape: the selection falls back to the focused row, a file's alone; the anchor stays the shell's. */
export function collapseTo(sel: Selection, key: string | undefined, rows: readonly TreeRow[]): Selection {
  const row = rows.find((r) => r.key === key);
  return { keys: row?.kind === "file" ? [row.key] : [], anchor: sel.anchor };
}

/** Whether two selections hold the same rows, in any order. */
export function sameKeys(a: readonly string[], b: readonly string[]): boolean {
  return a.length === b.length && a.every((k) => b.includes(k));
}

/**
 * The rows a menu acts on. By the mouse on the row `key`: the whole selection when the row is in
 * it, else that row alone (a group or a folder is never in it: its menu is of the files beneath
 * it); off the rows, none (the list's own menu). By a key (the Menu key, Shift+F10) with the row
 * `key` focused: the selection, or that row when nothing is selected, since Ctrl+arrows move the
 * focus away from what is selected.
 */
export function targetsOf(keys: readonly string[], key: string | undefined, via: "mouse" | "key", rows: readonly TreeRow[]): TreeRow[] {
  const set = new Set(keys);
  const selected = rows.filter((r) => r.kind === "file" && set.has(r.key));
  const row = rows.find((r) => r.key === key);
  if (row === undefined) return via === "key" ? selected : [];
  if (selected.length === 0 || (via === "mouse" && !set.has(row.key))) return [row];
  return selected;
}

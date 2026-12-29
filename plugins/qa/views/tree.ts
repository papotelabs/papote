// The scenarios as a tree of folders: the rows the list draws (folders first, then the scenarios of
// a folder, each at its depth), and the small path helpers the tab shares. Pure: no drawing.

import type { ScenarioRow } from "../shared/types.ts";

/** A folder row's key; a scenario's key is its id, which never holds a `:`. */
export const DIR_KEY = "dir:";

export type TreeRow =
  | { kind: "dir"; key: string; path: string; name: string; depth: number; expanded: boolean; count: number }
  | { kind: "scenario"; key: string; depth: number; scenario: ScenarioRow };

export const isDirKey = (key: string): boolean => key.startsWith(DIR_KEY);
export const dirOfKey = (key: string): string => key.slice(DIR_KEY.length);

/** The folder that holds folder `path` ("" for a top-level one). */
export const parentOf = (path: string): string => path.slice(0, Math.max(0, path.lastIndexOf("/")));
/** The last segment of `path`. */
export const lastSegment = (path: string): string => path.slice(path.lastIndexOf("/") + 1);
/** `name` inside folder `dir`. */
export const joinPath = (dir: string, name: string): string => (dir === "" ? name : `${dir}/${name}`);

/** Whether `path` is folder `dir` or inside it. */
const within = (path: string, dir: string): boolean => path === dir || path.startsWith(`${dir}/`);

/** The scenarios of `rows` in folder `dir` or any folder under it, in their order. */
export const underDir = <T extends { dir: string }>(rows: readonly T[], dir: string): T[] => rows.filter((x) => within(x.dir, dir));

/** A folder path as typed, `a/b`: trimmed, empty segments dropped ("" is the top level). */
export function cleanDir(typed: string): string {
  return typed.split(/[\\/]/).map((t) => t.trim()).filter((t) => t !== "").join("/");
}

/** Whether folder `path` holds no scenario and no folder, among `scenarios` and `dirs`. */
export function isEmptyDir(path: string, scenarios: readonly { dir: string }[], dirs: readonly string[]): boolean {
  return underDir(scenarios, path).length === 0 && !dirs.some((d) => d !== path && within(d, path));
}

/** `dirs` and every folder above them, once, sorted. */
export function withParents(dirs: readonly string[]): string[] {
  const all = new Set<string>();
  for (const dir of dirs) {
    for (let d = dir; d !== ""; d = parentOf(d)) all.add(d);
  }
  return [...all].sort((a, b) => a.localeCompare(b));
}

/**
 * The rows to draw for `rows` (the scenarios the filter lets through): the folders in use, those of
 * `dirs` too unless `narrowed` (a filter is on: only the folders that hold a match, all open), a
 * folder in `collapsed` hiding what it holds.
 */
export function treeRows(rows: readonly ScenarioRow[], dirs: readonly string[], collapsed: ReadonlySet<string>, narrowed: boolean): TreeRow[] {
  const known = withParents([...rows.map((x) => x.dir), ...(narrowed ? [] : dirs)]);
  const out: TreeRow[] = [];
  const walk = (parent: string, depth: number): void => {
    for (const path of known.filter((d) => parentOf(d) === parent)) {
      const expanded = narrowed || !collapsed.has(path);
      out.push({ kind: "dir", key: DIR_KEY + path, path, name: lastSegment(path), depth, expanded, count: underDir(rows, path).length });
      if (expanded) walk(path, depth + 1);
    }
    for (const scenario of rows) {
      if (scenario.dir === parent) out.push({ kind: "scenario", key: scenario.id, depth, scenario });
    }
  };
  walk("", 0);
  return out;
}

/** What a `select` event of the list says: the shell's selection, and the row and modifiers of the gesture. */
export interface Gesture {
  selected: readonly string[];
  key?: string;
  index?: number;
  anchor?: number;
  mods?: { ctrl: boolean; shift: boolean };
}

/** What the list knew before a gesture: the key of the row its last selection without Shift was on (null: none), and the keys selected. */
export interface Before {
  anchor: string | null;
  selected: readonly string[];
}

/**
 * The keys a gesture selects, among the `rows` the list draws (filtered, in tree order). Without
 * Shift, the shell's selection stands. With Shift, the shell's range is not trusted: it leaves out
 * the rows far from the screen, and starts at its `anchor`, a row number it keeps while the rows
 * change. The range runs from `before.anchor`, found by key (else the shell's anchor row, else the
 * row clicked alone), to the row clicked (by `key`, else `index`), whole and in the rows' order; an
 * open folder's row in it stands for nothing (its scenarios are rows of their own). With Ctrl, it
 * comes after what `before` held outside it. A row clicked that is not drawn changes nothing.
 */
export function rangeKeys(g: Gesture, rows: readonly TreeRow[], before: Before): string[] {
  if (!g.mods?.shift) return [...g.selected];
  const keys = rows.map((r) => r.key);
  let end = -1;
  if (g.key !== undefined) end = keys.indexOf(g.key);
  else if (g.index !== undefined && keys[g.index] !== undefined) end = g.index;
  if (end < 0) return [...before.selected];
  let start = before.anchor === null ? -1 : keys.indexOf(before.anchor);
  if (start < 0) start = g.anchor !== undefined && keys[g.anchor] !== undefined ? g.anchor : end;
  const range = rows
    .slice(Math.min(start, end), Math.max(start, end) + 1)
    .filter((r) => r.kind !== "dir" || !r.expanded)
    .map((r) => r.key);
  if (!g.mods.ctrl) return range;
  const inRange = new Set(range);
  return [...before.selected.filter((k) => !inRange.has(k)), ...range];
}

/** The key of the row a gesture selected without Shift (where the shell's next Shift range starts), else `anchor` as it was. */
export function anchorAfter(g: Gesture, rows: readonly TreeRow[], anchor: string | null): string | null {
  if (g.mods?.shift) return anchor;
  return g.key ?? (g.index === undefined ? undefined : rows[g.index]?.key) ?? anchor;
}

/** The ids a list selection stands for: a scenario's own, a folder's every scenario of `rows` under it; each once. */
export function idsOfKeys(keys: readonly string[], rows: readonly ScenarioRow[]): string[] {
  const ids = new Set<string>();
  for (const key of keys) {
    if (!isDirKey(key)) ids.add(key);
    else for (const x of underDir(rows, dirOfKey(key))) ids.add(x.id);
  }
  return [...ids];
}

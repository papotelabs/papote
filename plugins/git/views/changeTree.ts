// The Changes pane's tree, without the view: the groups Conflicts, Staged, Changes and Untracked
// (the non-empty ones), the folders under each, and the files, flattened to the rows a virtual
// `ui-tree` serves. A folder stays open until it is collapsed: the pane keeps the collapsed keys,
// so a new answer of the backend does not close what the person opened. Each row names the paths
// the Stage and Unstage buttons act on. Only a file's row is ever selected (selection.ts): a group
// or a folder stands for the files beneath it.

import { nameOf } from "@papote/plugin/view";
import type { ChangeRow, ChangesOk, DiffSideName } from "../shared/types.ts";
import type { EditTarget } from "./data.ts";
import { groupsOf } from "./model.ts";

export type RowKind = "group" | "folder" | "file";

/** One visible row of the tree. */
export interface TreeRow {
  key: string;
  depth: number;
  kind: RowKind;
  side: DiffSideName;
  /** A group's name, a folder's or a file's name. */
  label: string;
  /** The paths beneath a group or folder; a file's own. */
  paths: string[];
  /** A file's change. */
  change?: ChangeRow;
  /** A group or folder: whether it is open. */
  expanded?: boolean;
}

/** The key of a group's row. */
export const groupKey = (side: DiffSideName): string => `group:${side}`;
/** The key of a folder's row (the same folder is in each group it has changes in). */
export const folderKey = (side: DiffSideName, dir: string): string => `dir:${side}:${dir}`;
/** The key of a file's row. */
export const fileKey = (side: DiffSideName, path: string): string => `file:${side}:${path}`;

/** A folder of the tree: `label` is its name, or `a/b/c` for a compacted chain; `path` is the deepest folder's. */
export interface Dir {
  path: string;
  label: string;
  dirs: Map<string, Dir>;
  files: ChangeRow[];
  paths: string[];
}

const newDir = (path: string): Dir => ({ path, label: nameOf(path), dirs: new Map(), files: [], paths: [] });

/**
 * The tree with each chain of folders that has one folder and no file at each step shown as one
 * folder (VS Code's compact folders): its label joins the names (`a/b/c`) and its path, files and
 * paths are the deepest folder's. The root stays as it is; nothing in `dir` is changed.
 */
export function compactDirs(dir: Dir): Dir {
  const dirs = new Map<string, Dir>();
  for (const sub of dir.dirs.values()) {
    let deepest = sub;
    let label = sub.label;
    for (let next = onlyDir(deepest); next !== null; next = onlyDir(deepest)) {
      label = `${label}/${next.label}`;
      deepest = next;
    }
    const merged = compactDirs(deepest);
    dirs.set(label, { ...merged, label });
  }
  return { ...dir, dirs };
}

/** The one folder of a folder that has no file, else null. */
function onlyDir(dir: Dir): Dir | null {
  if (dir.files.length > 0 || dir.dirs.size !== 1) return null;
  return dir.dirs.values().next().value ?? null;
}

/** The rows' paths as a tree of folders; a `Map` keeps a folder named `__proto__` a folder. */
export function dirsOf(rows: readonly ChangeRow[]): Dir {
  const root = newDir("");
  for (const row of rows) {
    const names = row.path.split("/");
    names.pop();
    let dir = root;
    dir.paths.push(row.path);
    for (const name of names) {
      let next = dir.dirs.get(name);
      if (!next) {
        next = newDir(dir.path === "" ? name : `${dir.path}/${name}`);
        dir.dirs.set(name, next);
      }
      dir = next;
      dir.paths.push(row.path);
    }
    dir.files.push(row);
  }
  return root;
}

/** The rows of the tree for an answer: `collapsed` holds the keys of the groups and folders closed. */
export function treeRows(changes: ChangesOk, collapsed: ReadonlySet<string>, labels: Record<DiffSideName, string>, locale: string, compact = false): TreeRow[] {
  const collator = new Intl.Collator(locale, { numeric: true });
  const out: TreeRow[] = [];
  const walk = (dir: Dir, side: DiffSideName, depth: number): void => {
    for (const sub of [...dir.dirs.values()].sort((a, b) => collator.compare(a.label, b.label))) {
      const key = folderKey(side, sub.path);
      const expanded = !collapsed.has(key);
      out.push({ key, depth, kind: "folder", side, label: sub.label, paths: sub.paths, expanded });
      if (expanded) walk(sub, side, depth + 1);
    }
    for (const change of [...dir.files].sort((a, b) => collator.compare(nameOf(a.path), nameOf(b.path)))) {
      out.push({ key: fileKey(side, change.path), depth, kind: "file", side, label: nameOf(change.path), paths: [change.path], change });
    }
  };
  for (const { side, rows } of groupsOf(changes)) {
    if (rows.length === 0) continue;
    const key = groupKey(side);
    const expanded = !collapsed.has(key);
    out.push({ key, depth: 0, kind: "group", side, label: labels[side], paths: rows.map((r) => r.path), expanded });
    if (expanded) walk(compact ? compactDirs(dirsOf(rows)) : dirsOf(rows), side, 1);
  }
  return out;
}

/** The keys of the files beneath a row, shown or not: a file's own, a group's or a folder's every file. */
export function filesUnder(row: TreeRow): string[] {
  return row.kind === "file" ? [row.key] : row.paths.map((path) => fileKey(row.side, path));
}

/** The keys of the rows that must be open for every file beneath `row` to show: its group and each folder above one of its files. */
export function keysToShow(row: TreeRow): string[] {
  const keys = new Set([groupKey(row.side)]);
  for (const path of row.paths) {
    const names = path.split("/");
    names.pop();
    let dir = "";
    for (const name of names) {
      dir = dir === "" ? name : `${dir}/${name}`;
      keys.add(folderKey(row.side, dir));
    }
  }
  return [...keys];
}

/** Whether a read holds every change there is: no filter, nothing cut off, and no conflict that `all` would mark resolved. */
function isComplete(changes: ChangesOk, filtered: boolean): boolean {
  return !filtered && !changes.truncated && changes.more !== true && changes.conflicts.length === 0;
}

/**
 * What Stage all changes acts on: Changes and Untracked together, everything (`all: true`) when
 * the list is complete, else their paths; never a conflict. Null when there is nothing to stage.
 */
export function everyChange(changes: ChangesOk, filtered: boolean): EditTarget | null {
  const rows = [...changes.unstaged, ...changes.untracked];
  if (rows.length === 0) return null;
  return isComplete(changes, filtered) ? { all: true } : { paths: rows.map((r) => r.path) };
}

/**
 * What a group's Stage all or Unstage all acts on: everything (`all: true`) when the group is
 * all there is to act on and the list is complete (no filter, nothing cut off), else its paths.
 * `git add --all` would also take the untracked files of the other group, and mark every
 * conflict resolved.
 */
export function groupTarget(changes: ChangesOk, side: DiffSideName, filtered: boolean): EditTarget {
  const rows = groupsOf(changes).find((g) => g.side === side)?.rows ?? [];
  const complete = isComplete(changes, filtered);
  const alone = (other: ChangeRow[]): boolean => complete && other.length === 0;
  if (side === "staged" && complete) return { all: true };
  if (side === "unstaged" && alone(changes.untracked)) return { all: true };
  if (side === "untracked" && alone(changes.unstaged)) return { all: true };
  return { paths: rows.map((r) => r.path) };
}

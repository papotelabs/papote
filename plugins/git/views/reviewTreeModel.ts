// The Review screen's list, without the view: the options the person keeps for the whole plugin
// (the diff's layout, Hide whitespace, how the list is drawn), the filter and the chips, the rows
// of the tree or of the flat list (sorted, viewed files in place, at the end or hidden), a folder's
// viewed count, and which file comes next. A file is "viewed" when the backend's mark says
// `reviewed`; `modified` (changed since it was viewed) is an edited file, not a viewed one.

import { nameOf, type DiffLayout } from "@papote/plugin/view";
import type { ReviewCounts, ReviewRow } from "../shared/review.ts";
import { compactDirs, dirsOf, fileKey, folderKey, type Dir } from "./changeTree.ts";

/** The `viewState` key of the options, kept for the whole plugin: they are not a review's. */
export const OPTIONS_KEY = "review.options";

export type ListMode = "tree" | "flat";
export type SortBy = "path" | "changes" | "status";
export type ViewedPlace = "inplace" | "end" | "hidden";
export type Chip = "all" | "unviewed" | "edited";

export const LIST_MODES: readonly ListMode[] = ["tree", "flat"];
export const SORTS: readonly SortBy[] = ["path", "changes", "status"];
export const VIEWED_PLACES: readonly ViewedPlace[] = ["inplace", "end", "hidden"];
export const CHIPS: readonly Chip[] = ["all", "unviewed", "edited"];

/** What is kept: the diff's layout (null: the view's width decides), Hide whitespace, and the list's options. */
export interface ReviewOptions {
  layout: DiffLayout | null;
  hideWhitespace: boolean;
  /** Whether the person has chosen Hide whitespace (on or off): until then, the Diff whitespace setting applies. */
  whitespaceChosen: boolean;
  list: ListMode;
  sort: SortBy;
  viewed: ViewedPlace;
  compact: boolean;
}

export const DEFAULT_OPTIONS: ReviewOptions = { layout: null, hideWhitespace: false, whitespaceChosen: false, list: "tree", sort: "path", viewed: "inplace", compact: true };

const pick = <T extends string>(v: unknown, allowed: readonly T[], fallback: T): T => (allowed as readonly unknown[]).includes(v) ? (v as T) : fallback;

/** The options read back from the store: each field checked, the default for one that is not valid. */
export function readOptions(kept: unknown): ReviewOptions {
  const o = typeof kept === "object" && kept !== null ? (kept as Record<string, unknown>) : {};
  const d = DEFAULT_OPTIONS;
  return {
    layout: o.layout === "inline" || o.layout === "split" ? o.layout : null,
    hideWhitespace: typeof o.hideWhitespace === "boolean" ? o.hideWhitespace : d.hideWhitespace,
    whitespaceChosen: o.whitespaceChosen === true,
    list: pick(o.list, LIST_MODES, d.list),
    sort: pick(o.sort, SORTS, d.sort),
    viewed: pick(o.viewed, VIEWED_PLACES, d.viewed),
    compact: typeof o.compact === "boolean" ? o.compact : d.compact,
  };
}

export const isViewed = (f: ReviewRow): boolean => f.review === "reviewed";
export const isEdited = (f: ReviewRow): boolean => f.review === "modified";

/** What the filter field and the chips ask of the list. */
export interface ListFilter {
  text: string;
  chip: Chip;
}

/** The files that pass the filter (by path, case-insensitive; a renamed file by its old path too), the chip, and Viewed files: Hidden. */
export function filterFiles(files: readonly ReviewRow[], filter: ListFilter, options: ReviewOptions): ReviewRow[] {
  const text = filter.text.trim().toLowerCase();
  return files.filter((f) => {
    if (text !== "" && !f.path.toLowerCase().includes(text) && !(f.from ?? "").toLowerCase().includes(text)) return false;
    if (filter.chip === "unviewed" && isViewed(f)) return false;
    if (filter.chip === "edited" && !isEdited(f)) return false;
    return !(options.viewed === "hidden" && isViewed(f));
  });
}

const STATUS_ORDER = ["A", "M", "R", "C", "D"];
const statusRank = (letter: string): number => {
  const i = STATUS_ORDER.indexOf(letter.charAt(0));
  return i < 0 ? STATUS_ORDER.length : i;
};
const changedLines = (f: ReviewRow): number => (f.added ?? 0) + (f.removed ?? 0);

/** The files in the order of `sort` (a copy); equal ones by path. */
export function sortFiles(files: readonly ReviewRow[], sort: SortBy, locale: string): ReviewRow[] {
  const collator = new Intl.Collator(locale, { numeric: true });
  const byPath = (a: ReviewRow, b: ReviewRow): number => collator.compare(a.path, b.path);
  const compare = (a: ReviewRow, b: ReviewRow): number => {
    if (sort === "changes") return changedLines(b) - changedLines(a) || byPath(a, b);
    if (sort === "status") return statusRank(a.letter) - statusRank(b.letter) || byPath(a, b);
    return byPath(a, b);
  };
  return [...files].sort(compare);
}

/** `files` with the viewed ones after the others when Viewed files is At the end (the order inside each part kept). */
export function placeViewed(files: readonly ReviewRow[], viewed: ViewedPlace): ReviewRow[] {
  if (viewed !== "end") return [...files];
  return [...files.filter((f) => !isViewed(f)), ...files.filter(isViewed)];
}

/** One row of the list the tree draws: a folder (with how many of its files are viewed) or a file. */
export interface ListRow {
  key: string;
  depth: number;
  kind: "folder" | "file";
  /** A folder's (compact) name; a file's name, or its whole path in the flat list. */
  label: string;
  expanded?: boolean;
  file?: ReviewRow;
  /** A folder's files, viewed and in all. */
  viewed?: number;
  total?: number;
}

const treeOf = (files: readonly ReviewRow[], compact: boolean): Dir => {
  const dir = dirsOf(files.map((f) => ({ path: f.path, letter: f.letter })));
  return compact ? compactDirs(dir) : dir;
};

/** The rows of the files `shown` (already filtered): a tree of folders or a flat list, sorted and placed by `options`; `collapsed` holds the closed folders' keys. */
export function listRows(shown: readonly ReviewRow[], options: ReviewOptions, collapsed: ReadonlySet<string>, locale: string): ListRow[] {
  const sorted = placeViewed(sortFiles(shown, options.sort, locale), options.viewed);
  if (options.list === "flat") return sorted.map((f) => ({ key: fileKey("unstaged", f.path), depth: 0, kind: "file", label: f.path, file: f }));
  const byPath = new Map(sorted.map((f) => [f.path, f]));
  const rank = new Map(sorted.map((f, i) => [f.path, i]));
  const collator = new Intl.Collator(locale, { numeric: true });
  const out: ListRow[] = [];
  const walk = (dir: Dir, depth: number): void => {
    for (const sub of [...dir.dirs.values()].sort((a, b) => collator.compare(a.label, b.label))) {
      const key = folderKey("unstaged", sub.path);
      const expanded = !collapsed.has(key);
      const inside = sub.paths.map((p) => byPath.get(p)).filter((f): f is ReviewRow => f !== undefined);
      out.push({ key, depth, kind: "folder", label: sub.label, expanded, viewed: inside.filter(isViewed).length, total: inside.length });
      if (expanded) walk(sub, depth + 1);
    }
    const here = dir.files.map((c) => byPath.get(c.path)).filter((f): f is ReviewRow => f !== undefined);
    here.sort((a, b) => (rank.get(a.path) ?? 0) - (rank.get(b.path) ?? 0));
    for (const f of here) out.push({ key: fileKey("unstaged", f.path), depth, kind: "file", label: nameOf(f.path), file: f });
  };
  walk(treeOf(shown, options.compact), 0);
  return out;
}

/** The paths of the files in the order the list shows them, folders open or not: what Previous, Next and n walk. */
export function fileOrder(shown: readonly ReviewRow[], options: ReviewOptions, locale: string): string[] {
  return listRows(shown, options, new Set(), locale).flatMap((r) => (r.file ? [r.file.path] : []));
}

const foldersOf = (dir: Dir, out: Dir[] = []): Dir[] => {
  for (const sub of dir.dirs.values()) {
    out.push(sub);
    foldersOf(sub, out);
  }
  return out;
};

/** The keys of the folders whose files are all viewed: they start closed. */
export function viewedFolders(files: readonly ReviewRow[], compact: boolean): string[] {
  const viewed = new Set(files.filter(isViewed).map((f) => f.path));
  return foldersOf(treeOf(files, compact))
    .filter((d) => d.paths.length > 0 && d.paths.every((p) => viewed.has(p)))
    .map((d) => folderKey("unstaged", d.path));
}

/** The keys of every folder: Collapse all. */
export function allFolders(files: readonly ReviewRow[], compact: boolean): string[] {
  return foldersOf(treeOf(files, compact)).map((d) => folderKey("unstaged", d.path));
}

/** The keys of the folders above `path`, compact or not: what must be open for its row to show. */
export function foldersAbove(path: string, compact: boolean, files: readonly ReviewRow[]): string[] {
  return foldersOf(treeOf(files, compact))
    .filter((d) => d.paths.includes(path))
    .map((d) => folderKey("unstaged", d.path));
}

/** The summary bar's facts. */
export interface Summary {
  total: number;
  viewed: number;
  edited: number;
  added: number;
  removed: number;
}

export function summarize(files: readonly ReviewRow[]): Summary {
  const s: Summary = { total: files.length, viewed: 0, edited: 0, added: 0, removed: 0 };
  for (const f of files) {
    if (isViewed(f)) s.viewed += 1;
    if (isEdited(f)) s.edited += 1;
    s.added += f.added ?? 0;
    s.removed += f.removed ?? 0;
  }
  return s;
}

/** The counts of a review's files, as the backend gives them. */
export function countsOf(files: readonly ReviewRow[]): ReviewCounts {
  const s = summarize(files);
  return { reviewed: s.viewed, modified: s.edited, unreviewed: s.total - s.viewed - s.edited };
}

/** Whether there is something to review and all of it is viewed. */
export const allViewed = (files: readonly ReviewRow[]): boolean => files.length > 0 && files.every(isViewed);

/**
 * The next file of `order` (after `current`, from the top when `current` is none) that is not
 * viewed, going round the end; null when there is none besides `current`.
 */
export function nextUnviewed(order: readonly string[], files: ReadonlyMap<string, ReviewRow>, current: string | null): string | null {
  const at = current === null ? -1 : order.indexOf(current);
  for (let i = 1; i <= order.length; i += 1) {
    const path = order[(at + i + order.length) % order.length];
    if (path === undefined || path === current) continue;
    const file = files.get(path);
    if (file !== undefined && !isViewed(file)) return path;
  }
  return null;
}

/**
 * The file a review opens on, `order` being its files as the list shows them: the one `asked` (an
 * address's, kept even when the review lacks it: the screen then says so), else `current` while it
 * is still there, else the first not viewed; null when all are viewed.
 */
export function firstShown(files: readonly ReviewRow[], order: readonly string[], asked: string | null, current: string | null): string | null {
  if (asked !== null) return asked;
  if (current !== null && files.some((f) => f.path === current)) return current;
  const first = nextUnviewed(order, new Map(files.map((f) => [f.path, f])), null);
  return first ?? (allViewed(files) ? null : (files[0]?.path ?? null));
}

/** The file `delta` places from `current` in `order` (no wrapping); the first one when `current` is none. */
export function neighbour(order: readonly string[], current: string | null, delta: 1 | -1): string | null {
  const at = current === null ? -1 : order.indexOf(current);
  if (at < 0) return order[delta === 1 ? 0 : order.length - 1] ?? null;
  return order[at + delta] ?? null;
}

/** The key of the row `delta` places from `key` in `rows`, kept inside the list; the first row when `key` is none. */
export function moveRow(rows: readonly ListRow[], key: string | null, delta: 1 | -1): string | null {
  if (rows.length === 0) return null;
  const at = key === null ? -1 : rows.findIndex((r) => r.key === key);
  if (at < 0) return rows[delta === 1 ? 0 : rows.length - 1]?.key ?? null;
  return rows[Math.min(rows.length - 1, Math.max(0, at + delta))]?.key ?? null;
}

/** The path a file row's key stands for; null for a folder's. */
export function pathOfKey(rows: readonly ListRow[], key: string): string | null {
  return rows.find((r) => r.key === key)?.file?.path ?? null;
}

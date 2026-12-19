// Rename and code actions, as data (wiki: Code editor widget, "Extension points"): reading what the
// `rename` and `actions` slots answer, and placing the edits an answer holds in the buffer. No DOM
// and no CodeMirror view here; anything malformed is left out, never thrown, as extensionItems.ts
// does. A file's edits are all-or-nothing: one malformed change drops that file's whole edit list,
// and an action with a bad edit is not offered, since half a rename is worse than none.

import type { Text } from "@codemirror/state";
import { CODE_ACTION_KINDS, type CodeActionKind, type FileEdit } from "@papote/plugin";
import { isRecord } from "../api/patch";
import { MAX_ITEMS, contributorOf, posOf, str, whole, type Frame } from "./extensionItems";

/** The symbol to rename, placed in the buffer, and the name the input starts with. */
export interface RenamePlace {
  from: number;
  to: number;
  placeholder: string;
}

/** What the `rename` slot answered with a new name: the edits of the best contributor that had some. */
export interface RenameEdits {
  plugin: string;
  edits: FileEdit[];
  /** Some changes (a file rename) were left out. */
  partial: boolean;
}

/** One fix or refactoring offered, its edits already read. */
export interface CodeAction {
  plugin: string;
  priority: number;
  title: string;
  kind: CodeActionKind | null;
  preferred: boolean;
  diagnostic: string | null;
  edits: FileEdit[];
}

/** The most files and changes one answer may carry (a runaway contributor). */
const MAX_FILES = 2000;
const MAX_CHANGES = 20_000;
/** The most text one change may insert. */
const MAX_INSERT = 1_000_000;

const KINDS: ReadonlySet<unknown> = new Set<CodeActionKind>(CODE_ACTION_KINDS);

const isPlace = (v: unknown): v is { line: number; col: number } => isRecord(v) && whole(v.line) && v.line >= 1 && whole(v.col) && v.col >= 0;

/** One file's edit as written (`FileEdit`), or null when anything in it is malformed. */
function fileEditOf(v: unknown): FileEdit | null {
  if (!isRecord(v)) return null;
  const path = str(v.path, 4096);
  if (!path || !Array.isArray(v.changes) || v.changes.length > MAX_CHANGES) return null;
  const changes: FileEdit["changes"] = [];
  for (const c of v.changes as unknown[]) {
    if (!isRecord(c) || !isPlace(c.from) || !isPlace(c.to) || typeof c.insert !== "string" || c.insert.length > MAX_INSERT) return null;
    changes.push({ from: { line: c.from.line, col: c.from.col }, to: { line: c.to.line, col: c.to.col }, insert: c.insert });
  }
  return { path: path.replaceAll("\\", "/"), changes };
}

/** The `FileEdit`s of a list as written; null when it is not a list or any entry is malformed. */
export function fileEditsOf(v: unknown): FileEdit[] | null {
  if (!Array.isArray(v) || v.length > MAX_FILES) return null;
  const edits: FileEdit[] = [];
  for (const e of v as unknown[]) {
    const edit = fileEditOf(e);
    if (!edit) return null;
    edits.push(edit);
  }
  return edits;
}

/** The symbol the best contributor found at the position (prepare), placed in `frame`; null when none found one. */
export function renamePlaceOf(results: readonly unknown[], frame: Frame): RenamePlace | null {
  const answers = results.flatMap((r) => {
    const by = contributorOf(r, true);
    return by?.slot === "rename" && isRecord(r) && Array.isArray(r.items) ? [{ by, items: r.items as unknown[] }] : [];
  }).sort((a, b) => b.by.priority - a.by.priority);
  for (const { items } of answers) {
    for (const item of items.slice(0, MAX_ITEMS)) {
      if (!isRecord(item) || !isRecord(item.range)) continue;
      const from = posOf(frame, item.range.from);
      const to = posOf(frame, item.range.to, -1);
      const placeholder = typeof item.placeholder === "string" ? item.placeholder.slice(0, 500) : null;
      if (from !== null && to !== null && to >= from && placeholder) return { from, to, placeholder };
    }
  }
  return null;
}

/** The edits the best contributor answered to a rename with `newName`; null when none has any. */
export function renameEditsOf(results: readonly unknown[]): RenameEdits | null {
  const answers = results.flatMap((r) => {
    const by = contributorOf(r, true);
    return by?.slot === "rename" && isRecord(r) && Array.isArray(r.items) ? [{ by, r, items: r.items as unknown[] }] : [];
  }).sort((a, b) => b.by.priority - a.by.priority);
  for (const { by, r, items } of answers) {
    const edits = fileEditsOf(items);
    if (edits?.some((e) => e.changes.length > 0)) return { plugin: by.plugin, edits, partial: r.partial === true };
  }
  return null;
}

const KIND_ORDER: Record<string, number> = { quickfix: 0, refactor: 1, source: 2 };

/**
 * The actions of the `actions` slot's results: preferred first, then quick fixes before refactorings
 * before the rest, then best contributor first; one title of one kind is kept once, the better one's.
 * An action whose edits are malformed, or that has none, is left out.
 */
export function actionsOf(results: readonly unknown[], only?: CodeActionKind): CodeAction[] {
  const found = results.flatMap((r): CodeAction[] => {
    const by = contributorOf(r, true);
    if (by?.slot !== "actions" || !isRecord(r) || !Array.isArray(r.items)) return [];
    return r.items.slice(0, MAX_ITEMS).flatMap((item: unknown): CodeAction[] => {
      const title = isRecord(item) ? str(item.title, 300) : null;
      if (!isRecord(item) || !title) return [];
      const edits = fileEditsOf(item.edits);
      if (!edits?.some((e) => e.changes.length > 0)) return [];
      const kind = KINDS.has(item.kind) ? (item.kind as CodeActionKind) : null;
      if (only !== undefined && kind !== only) return [];
      return [{ plugin: by.plugin, priority: by.priority, title, kind, preferred: item.preferred === true, diagnostic: str(item.diagnostic, 500), edits }];
    });
  });
  const rank = (a: CodeAction) => KIND_ORDER[a.kind ?? ""] ?? 3;
  found.sort((a, b) => Number(b.preferred) - Number(a.preferred) || rank(a) - rank(b) || b.priority - a.priority);
  const seen = new Set<string>();
  return found.filter((a) => {
    const key = `${a.kind ?? ""}\u0000${a.title}`;
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
}

/** Edits to the shown file, in buffer offsets, and the edits to the other files. */
export interface SplitEdits {
  here: { from: number; to: number; insert: string }[];
  others: FileEdit[];
}

/**
 * Splits `edits` into the changes to the file `path` (the buffer `doc`, as offsets) and the edits to
 * the other files (the changes of one file together, in order). Null when a change is off the text
 * or two changes to the shown file overlap: nothing should be applied then.
 */
export function splitEdits(doc: Text, path: string, edits: readonly FileEdit[]): SplitEdits | null {
  const here: SplitEdits["here"] = [];
  const others = new Map<string, FileEdit>();
  for (const edit of edits) {
    if (edit.path !== path) {
      const kept = others.get(edit.path);
      if (kept) kept.changes.push(...edit.changes);
      else others.set(edit.path, { path: edit.path, changes: [...edit.changes] });
      continue;
    }
    for (const c of edit.changes) {
      const from = exactPos(doc, c.from);
      const to = exactPos(doc, c.to);
      if (from === null || to === null || to < from) return null;
      here.push({ from, to, insert: c.insert });
    }
  }
  // Stable: two insertions at one place keep the order they were given.
  const sorted = here.map((c, i) => ({ c, i })).sort((a, b) => a.c.from - b.c.from || a.i - b.i).map((x) => x.c);
  for (let i = 1; i < sorted.length; i++) {
    const prev = sorted[i - 1];
    const next = sorted[i];
    if (prev && next && next.from < prev.to) return null;
  }
  return { here: sorted, others: [...others.values()] };
}

/** A line and column as an offset of `doc`; null off the text (a column past the line's end). */
function exactPos(doc: Text, at: { line: number; col: number }): number | null {
  if (at.line < 1 || at.line > doc.lines) return null;
  const line = doc.line(at.line);
  return at.col <= line.length ? line.from + at.col : null;
}

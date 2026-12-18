// The edits a rename or a code action has for files other than the one shown (the code editor's
// `edits` event), as data: reading the event, turning a file's edits into the text changes the
// editor's `apply` takes, and working out the edits that put a file back as it was (the toast's
// Undo). No view and no backend here. Texts are compared with their line breaks as `\n`, as the
// editor and `editor.applyEdits` count lines (`\r\n` and `\r` are one break each).

import type { FileEdit, TextChange } from "@papote/plugin";
import { isObject } from "./util.ts";

/** The `edits` event, read. */
export interface EditsEvent {
  /** What was done (the action's title, `Renamed to "x"`). */
  label: string;
  edits: FileEdit[];
  /** Some changes (a file rename) were left out by the contributor. */
  partial: boolean;
  /** The shown file's buffer changed too. */
  here: boolean;
}

const isPlace = (v: unknown): v is { line: number; col: number } =>
  isObject(v) && Number.isInteger(v.line) && (v.line as number) >= 1 && Number.isInteger(v.col) && (v.col as number) >= 0;

/** One file's edit as written, or null when anything in it is malformed. */
function readEdit(v: unknown): FileEdit | null {
  if (!isObject(v) || typeof v.path !== "string" || v.path === "" || !Array.isArray(v.changes)) return null;
  const changes: FileEdit["changes"] = [];
  for (const c of v.changes as unknown[]) {
    if (!isObject(c) || !isPlace(c.from) || !isPlace(c.to) || typeof c.insert !== "string") return null;
    changes.push({ from: { line: c.from.line, col: c.from.col }, to: { line: c.to.line, col: c.to.col }, insert: c.insert });
  }
  return { path: v.path, changes };
}

/**
 * The `edits` event's payload, read; null when it is not one. The changes of one file named twice
 * are put together, and a file with no change is left out.
 */
export function readEdits(value: unknown): EditsEvent | null {
  if (!isObject(value) || typeof value.label !== "string" || !Array.isArray(value.edits)) return null;
  const byPath = new Map<string, FileEdit>();
  for (const e of value.edits as unknown[]) {
    const edit = readEdit(e);
    if (!edit) return null;
    const kept = byPath.get(edit.path);
    if (kept) kept.changes.push(...edit.changes);
    else byPath.set(edit.path, edit);
  }
  const edits = [...byPath.values()].filter((e) => e.changes.length > 0);
  return { label: value.label, edits, partial: value.partial === true, here: value.here === true };
}

/** A text with every line break as `\n`. */
export const normalized = (text: string): string => text.replace(/\r\n?/g, "\n");

/** Where each line of `text` (breaks as `\n`) starts. */
function lineStarts(text: string): number[] {
  const starts = [0];
  for (let i = text.indexOf("\n"); i !== -1; i = text.indexOf("\n", i + 1)) starts.push(i + 1);
  return starts;
}

/** The offset of `at` in `text`, or null when the line or the column is off it. */
function offsetIn(text: string, starts: readonly number[], at: { line: number; col: number }): number | null {
  const start = starts[at.line - 1];
  if (start === undefined) return null;
  const end = starts[at.line] === undefined ? text.length : (starts[at.line] ?? text.length) - 1;
  return start + at.col <= end ? start + at.col : null;
}

/** A change in offsets of the text, sorted: null when one is off the text or two overlap. */
function sortedChanges(text: string, edit: FileEdit): TextChange[] | null {
  const starts = lineStarts(text);
  const found: (TextChange & { n: number })[] = [];
  for (const [n, c] of edit.changes.entries()) {
    const from = offsetIn(text, starts, c.from);
    const to = offsetIn(text, starts, c.to);
    if (from === null || to === null || to < from) return null;
    found.push({ from, to, insert: normalized(c.insert), n });
  }
  found.sort((a, b) => a.from - b.from || a.n - b.n);
  for (let i = 1; i < found.length; i++) if ((found[i]?.from ?? 0) < (found[i - 1]?.to ?? 0)) return null;
  return found.map(({ from, to, insert }) => ({ from, to, insert }));
}

/**
 * The changes of `edit` as offsets in `text` (the file's text as the editor holds it as its base),
 * for the editor's `apply`; null when they do not fit the text.
 */
export function textChangesOf(text: string, edit: FileEdit): TextChange[] | null {
  return sortedChanges(normalized(text), edit);
}

/** The line and column of `offset` in `text`. */
function placeOf(starts: readonly number[], offset: number): { line: number; col: number } {
  let line = 0;
  for (let i = 0; i < starts.length; i++) if ((starts[i] ?? 0) <= offset) line = i;
  return { line: line + 1, col: offset - (starts[line] ?? 0) };
}

/**
 * The edit that undoes `edit` on a file whose text was `original` before it: its changes in the
 * text after, putting back what each replaced. Null when `edit` does not fit `original`.
 */
export function inverseOf(original: string, edit: FileEdit): FileEdit | null {
  const before = normalized(original);
  const changes = sortedChanges(before, edit);
  if (!changes) return null;
  let after = "";
  let last = 0;
  const spans: { from: number; to: number; insert: string }[] = [];
  for (const c of changes) {
    after += before.slice(last, c.from);
    spans.push({ from: after.length, to: after.length + c.insert.length, insert: before.slice(c.from, c.to) });
    after += c.insert;
    last = c.to;
  }
  after += before.slice(last);
  const starts = lineStarts(after);
  return { path: edit.path, changes: spans.map((s) => ({ from: placeOf(starts, s.from), to: placeOf(starts, s.to), insert: s.insert })) };
}

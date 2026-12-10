// The answers of the comparison of two refs (backend/src/compare.rs): `compare` (the files changed
// from the merge base of `base` and `head` to `head`, as a pull request shows them) and
// `compare.file` (one file's sides), and their checks: the view draws only from an answer that
// passed one.

import { isNum, isRec, isStr } from "./guards.ts";
import type { RefusedState } from "./types.ts";

/** One end of a comparison: the ref asked, the commit it names, and the remote branch it was found as. */
export interface CompareEnd {
  ref: string;
  commit: string;
  short: string;
  via?: string;
}

/** A file of a comparison: its letter (M, A, D, R, C, T) and its counts. */
export interface CompareRow {
  path: string;
  from?: string;
  letter: string;
  added?: number;
  removed?: number;
  binary?: boolean;
}

/** `compare`: the files changed from the merge base of `base` and `head` to `head`. */
export interface CompareOk {
  state: "ok";
  base: CompareEnd;
  head: CompareEnd;
  mergeBase: string;
  files: CompareRow[];
  total: number;
  listed: number;
  max: number;
  truncated: boolean;
  /** git's answer was over the runner's output cap: there are more files than `total`. */
  more: boolean;
  added: number;
  removed: number;
}

/** Why there is nothing to compare: a ref refused or not in the repository, no merge base, or the repository's state. */
export type CompareRefusedState = "bad-ref" | "missing-ref" | "no-merge-base" | RefusedState;

export interface CompareRefused {
  state: CompareRefusedState;
  message: string;
  which?: "base" | "head";
}

export type Compare = CompareOk | CompareRefused;

const REFUSED: ReadonlySet<string> = new Set(["bad-ref", "missing-ref", "no-merge-base", "not-repository", "outside", "bare", "git-missing", "timeout", "failed"]);

const numOrNull = (v: unknown): v is number | null => v === null || isNum(v);

function asEnd(v: unknown): CompareEnd | null {
  if (!isRec(v) || !isStr(v.ref) || !isStr(v.commit) || !isStr(v.short)) return null;
  return isStr(v.via) ? { ref: v.ref, commit: v.commit, short: v.short, via: v.via } : { ref: v.ref, commit: v.commit, short: v.short };
}

function asRow(v: unknown): CompareRow | null {
  if (!isRec(v) || !isStr(v.path) || !isStr(v.letter)) return null;
  const row: CompareRow = { path: v.path, letter: v.letter };
  if (isStr(v.from)) row.from = v.from;
  if (isNum(v.added)) row.added = v.added;
  if (isNum(v.removed)) row.removed = v.removed;
  if (v.binary === true) row.binary = true;
  return row;
}

export function asCompare(v: unknown): Compare | null {
  if (!isRec(v) || !isStr(v.state)) return null;
  if (REFUSED.has(v.state)) {
    if (!isStr(v.message)) return null;
    const refused: CompareRefused = { state: v.state as CompareRefusedState, message: v.message };
    if (v.which === "base" || v.which === "head") refused.which = v.which;
    return refused;
  }
  if (v.state !== "ok" || !isStr(v.mergeBase) || !Array.isArray(v.files)) return null;
  const [base, head] = [asEnd(v.base), asEnd(v.head)];
  if (!base || !head || !isNum(v.total) || !isNum(v.listed) || !isNum(v.max) || !isNum(v.added) || !isNum(v.removed)) return null;
  if (typeof v.truncated !== "boolean" || typeof v.more !== "boolean") return null;
  const files = v.files.map(asRow);
  if (!files.every((r): r is CompareRow => r !== null)) return null;
  return { state: "ok", base, head, mergeBase: v.mergeBase, files, total: v.total, listed: v.listed, max: v.max, truncated: v.truncated, more: v.more, added: v.added, removed: v.removed };
}

/** One side of a compared file: a commit's blob, or nothing. */
export interface CompareSide {
  ref: "commit" | "empty";
  commit?: string;
  path: string;
  size: number | null;
}

/** `compare.file`: what one file's diff compares, from the merge base (`base`) to `head`. */
export interface CompareFile {
  path: string;
  from?: string;
  base: string;
  head: string;
  a: CompareSide;
  b: CompareSide;
  added: number;
  removed: number;
  binary: boolean;
  submodule: boolean;
  tooLarge: boolean;
  maxDiffKB: number;
  whitespace: string;
  noChange: boolean;
}

function asSide(v: unknown): CompareSide | null {
  if (!isRec(v) || (v.ref !== "commit" && v.ref !== "empty") || !isStr(v.path) || !numOrNull(v.size ?? null)) return null;
  if (v.ref === "commit" && !isStr(v.commit)) return null;
  const side: CompareSide = { ref: v.ref, path: v.path, size: (v.size as number | null | undefined) ?? null };
  if (isStr(v.commit)) side.commit = v.commit;
  return side;
}

export function asCompareFile(v: unknown): CompareFile | null {
  if (!isRec(v) || !isStr(v.path) || !isStr(v.base) || !isStr(v.head) || !isStr(v.whitespace)) return null;
  const [a, b] = [asSide(v.a), asSide(v.b)];
  if (!a || !b || !isNum(v.added) || !isNum(v.removed) || !isNum(v.maxDiffKB)) return null;
  if (typeof v.binary !== "boolean" || typeof v.submodule !== "boolean" || typeof v.tooLarge !== "boolean" || typeof v.noChange !== "boolean") return null;
  const file: CompareFile = {
    path: v.path,
    base: v.base,
    head: v.head,
    a,
    b,
    added: v.added,
    removed: v.removed,
    binary: v.binary,
    submodule: v.submodule,
    tooLarge: v.tooLarge,
    maxDiffKB: v.maxDiffKB,
    whitespace: v.whitespace,
    noChange: v.noChange,
  };
  if (isStr(v.from)) file.from = v.from;
  return file;
}

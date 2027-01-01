// The answers of the Git tab's handlers (backend/src/handlers.rs, changes.rs, sides.rs), and their
// checks: a view draws only from an answer that passed one, so an older or broken backend shows
// "unreadable" rather than drawing half a state.

import { asRefusalBase, isNum, isRec, isStr, strings, type Rec, type RefusalBase } from "./guards.ts";

/** A row of a Changes group. `letter`: M, A, D, R, C, T, ? untracked, or git's two letters of a conflict. */
export interface ChangeRow {
  path: string;
  from?: string;
  letter: string;
  added?: number;
  removed?: number;
  binary?: boolean;
  submodule?: boolean;
}

/**
 * Why the repository cannot be read, as `changes` answers it; `worktree-gone`: the worktree the
 * view looks at (`folder`) is not there any more, and the view goes back to the main checkout;
 * `linked-worktree`: the folder is a linked worktree of a repository outside the workspace;
 * `git-dir-elsewhere`: its repository keeps its data outside the workspace, in a folder that is no
 * working folder (a bare repository's worktree, a `--separate-git-dir` repository).
 */
export const REFUSED_STATES = ["not-repository", "outside", "linked-worktree", "git-dir-elsewhere", "bare", "git-missing", "timeout", "failed", "worktree-gone"] as const;
export type RefusedState = (typeof REFUSED_STATES)[number];

export interface ChangesOk {
  state: "ok";
  top: string;
  branch: string | null;
  head: string | null;
  detached: boolean;
  unborn: boolean;
  upstream: string | null;
  ahead: number | null;
  behind: number | null;
  operation: string | null;
  conflicts: ChangeRow[];
  staged: ChangeRow[];
  unstaged: ChangeRow[];
  untracked: ChangeRow[];
  files: number;
  matched: number;
  listed: number;
  max: number;
  truncated: boolean;
  /** git's status was over the runner's output cap: there are more files than `files`. */
  more?: boolean;
  /** Whether the repository has a remote to push to; absent when the backend did not say. */
  hasRemote?: boolean;
  fingerprint: string;
}

export type Changes = ChangesOk | { state: RefusedState; message: string };

/** One side of a file's diff: where `ui-diff` reads it, and its size (null: not a file there). */
export interface SideRef {
  ref: "head" | "index" | "worktree" | "empty";
  path: string;
  size: number | null;
}

export type DiffSideName = "staged" | "unstaged" | "untracked" | "conflict";

export interface FileDiff {
  path: string;
  from?: string;
  side: DiffSideName;
  a: SideRef;
  b: SideRef;
  added: number;
  removed: number;
  binary: boolean;
  submodule: boolean;
  tooLarge: boolean;
  maxDiffKB: number;
  whitespace: string;
  /** No change once whitespace is ignored as `whitespace` says. */
  noChange: boolean;
}

const REFUSED: ReadonlySet<string> = new Set(REFUSED_STATES);
const REFS: ReadonlySet<string> = new Set(["head", "index", "worktree", "empty"]);
const SIDES: ReadonlySet<string> = new Set(["staged", "unstaged", "untracked", "conflict"]);

const strOrNull = (v: unknown): v is string | null => v === null || typeof v === "string";
const numOrNull = (v: unknown): v is number | null => v === null || isNum(v);

function asRow(v: unknown): ChangeRow | null {
  if (!isRec(v) || typeof v.path !== "string" || typeof v.letter !== "string") return null;
  const row: ChangeRow = { path: v.path, letter: v.letter };
  if (typeof v.from === "string") row.from = v.from;
  if (isNum(v.added)) row.added = v.added;
  if (isNum(v.removed)) row.removed = v.removed;
  if (v.binary === true) row.binary = true;
  if (v.submodule === true) row.submodule = true;
  return row;
}

function asRows(v: unknown): ChangeRow[] | null {
  if (!Array.isArray(v)) return null;
  const rows = v.map(asRow);
  return rows.every((r): r is ChangeRow => r !== null) ? rows : null;
}

export function asChanges(v: unknown): Changes | null {
  if (!isRec(v)) return null;
  if (typeof v.state === "string" && REFUSED.has(v.state)) {
    return typeof v.message === "string" ? { state: v.state as RefusedState, message: v.message } : null;
  }
  if (v.state !== "ok" || typeof v.top !== "string" || typeof v.fingerprint !== "string") return null;
  if (!strOrNull(v.branch) || !strOrNull(v.head) || !strOrNull(v.upstream) || !strOrNull(v.operation ?? null)) return null;
  if (!numOrNull(v.ahead ?? null) || !numOrNull(v.behind ?? null)) return null;
  if (typeof v.detached !== "boolean" || typeof v.unborn !== "boolean" || typeof v.truncated !== "boolean") return null;
  if (!isNum(v.files) || !isNum(v.matched) || !isNum(v.listed) || !isNum(v.max)) return null;
  const [conflicts, staged, unstaged, untracked] = [asRows(v.conflicts), asRows(v.staged), asRows(v.unstaged), asRows(v.untracked)];
  if (!conflicts || !staged || !unstaged || !untracked) return null;
  return {
    state: "ok",
    top: v.top,
    branch: v.branch,
    head: v.head,
    detached: v.detached,
    unborn: v.unborn,
    upstream: v.upstream,
    ahead: (v.ahead as number | null | undefined) ?? null,
    behind: (v.behind as number | null | undefined) ?? null,
    operation: (v.operation as string | null | undefined) ?? null,
    conflicts,
    staged,
    unstaged,
    untracked,
    files: v.files,
    matched: v.matched,
    listed: v.listed,
    max: v.max,
    truncated: v.truncated,
    ...(v.more === true ? { more: true } : {}),
    ...(typeof v.hasRemote === "boolean" ? { hasRemote: v.hasRemote } : {}),
    fingerprint: v.fingerprint,
  };
}

/** A write of the pane that was refused: `reason`, the backend's sentence and what goes with it. */
export interface EditRefusal extends RefusalBase {
  /** `commit`, conflicts, and `stage`, markers: the paths. */
  files?: string[];
  /** `commit`, no-identity: `userName` and/or `userEmail`. */
  missing?: string[];
  /** `push`, no-upstream: the branch and the remote (`remote`) it would go to. */
  branch?: string;
}

/** `stage` or `unstage` that worked: `count` paths, or everything. */
export interface Staged {
  ok: true;
  all: boolean;
  count?: number;
}

/** `commit` that worked: the short hash, the branch (null when detached) and the first line. */
export interface Committed {
  ok: true;
  commit: string;
  branch: string | null;
  summary: string;
  amended: boolean;
}

/** `push` that worked: where it went and what came of it. */
export interface Pushed {
  ok: true;
  remote: string;
  branch: string;
  ref: string;
  upToDate: boolean;
  newBranch: boolean;
  upstream: string | null;
  upstreamSet: boolean;
}

/** A refused write, or null when `v` is not one. */
export function asEditRefusal(v: unknown): EditRefusal | null {
  const base = asRefusalBase(v);
  if (base === null || !isRec(v)) return null;
  const refusal: EditRefusal = base;
  const files = strings(v.files);
  if (files) refusal.files = files;
  const missing = strings(v.missing);
  if (missing) refusal.missing = missing;
  if (isStr(v.branch)) refusal.branch = v.branch;
  return refusal;
}

/** The answer of `stage` or `unstage`. */
export function asStaged(v: unknown): Staged | EditRefusal | null {
  if (!isRec(v)) return null;
  if (v.ok === false) return asEditRefusal(v);
  if (v.ok !== true || typeof v.all !== "boolean") return null;
  return isNum(v.count) ? { ok: true, all: v.all, count: v.count } : { ok: true, all: v.all };
}

/** The answer of `commit`. */
export function asCommitted(v: unknown): Committed | EditRefusal | null {
  if (!isRec(v)) return null;
  if (v.ok === false) return asEditRefusal(v);
  if (v.ok !== true || typeof v.commit !== "string" || typeof v.summary !== "string" || typeof v.amended !== "boolean" || !strOrNull(v.branch ?? null)) return null;
  return { ok: true, commit: v.commit, branch: (v.branch as string | null | undefined) ?? null, summary: v.summary, amended: v.amended };
}

/** The answer of `push`. */
export function asPushed(v: unknown): Pushed | EditRefusal | null {
  if (!isRec(v)) return null;
  if (v.ok === false) return asEditRefusal(v);
  if (v.ok !== true || typeof v.remote !== "string" || typeof v.branch !== "string" || typeof v.ref !== "string") return null;
  if (typeof v.upToDate !== "boolean" || typeof v.newBranch !== "boolean" || typeof v.upstreamSet !== "boolean" || !strOrNull(v.upstream ?? null)) return null;
  return { ok: true, remote: v.remote, branch: v.branch, ref: v.ref, upToDate: v.upToDate, newBranch: v.newBranch, upstream: (v.upstream as string | null | undefined) ?? null, upstreamSet: v.upstreamSet };
}

/** A branch, tag or HEAD on a commit of the history. */
export interface HistoryRef {
  name: string;
  kind: "head" | "branch" | "remote" | "tag";
}

/** One commit of a `history` page. */
export interface HistoryCommit {
  hash: string;
  short: string;
  parents: string[];
  author: string;
  date: string;
  subject: string;
  refs: HistoryRef[];
  /** A shallow clone's oldest commit: `parents` were not fetched, and the history stops here. */
  shallow?: true;
}

/** A page of the log, newest first: `skip` commits were left before it, `more` says there are further ones. */
export interface History {
  commits: HistoryCommit[];
  more: boolean;
  skip: number;
}

const REF_KINDS: ReadonlySet<string> = new Set(["head", "branch", "remote", "tag"]);

function asRef(v: unknown): HistoryRef | null {
  if (!isRec(v) || typeof v.name !== "string" || typeof v.kind !== "string" || !REF_KINDS.has(v.kind)) return null;
  return { name: v.name, kind: v.kind as HistoryRef["kind"] };
}

function asCommit(v: unknown): HistoryCommit | null {
  if (!isRec(v) || typeof v.hash !== "string" || typeof v.short !== "string" || typeof v.author !== "string" || typeof v.date !== "string" || typeof v.subject !== "string") return null;
  const parents = strings(v.parents);
  const refs = Array.isArray(v.refs) ? v.refs.map(asRef) : [];
  if (!parents || !refs.every((r): r is HistoryRef => r !== null)) return null;
  return { hash: v.hash, short: v.short, parents, author: v.author, date: v.date, subject: v.subject, refs, ...(v.shallow === true ? { shallow: true as const } : {}) };
}

/** The answer of `history`. */
export function asHistory(v: unknown): History | null {
  if (!isRec(v) || !Array.isArray(v.commits) || typeof v.more !== "boolean" || !isNum(v.skip)) return null;
  const commits = v.commits.map(asCommit);
  return commits.every((c): c is HistoryCommit => c !== null) ? { commits, more: v.more, skip: v.skip } : null;
}

/** A run of blame lines: `hash` null when the lines are not committed yet. */
export interface BlameRun {
  start: number;
  end: number;
  hash: string | null;
  author: string | null;
  date: string | null;
  summary: string | null;
}

/** Why a file has no text to draw, for `blame` and `conflict`. */
export type NoTextState = "no-commits" | "missing" | "binary" | "too-large" | "untracked" | "not-conflicted";

const NO_TEXT: ReadonlySet<string> = new Set(["no-commits", "missing", "binary", "too-large", "untracked", "not-conflicted"]);

/** A file the views cannot draw, and why (the backend's sentence). */
export interface NoText {
  state: NoTextState;
  message: string;
}

/** The answer of `blame`: the file's text and its runs. */
export interface BlameOk {
  state: "ok";
  path: string;
  text: string;
  rows: BlameRun[];
}

function asRun(v: unknown): BlameRun | null {
  if (!isRec(v) || !isNum(v.start) || !isNum(v.end)) return null;
  const text = (x: unknown): string | null => (typeof x === "string" ? x : null);
  return { start: v.start, end: v.end, hash: text(v.hash), author: text(v.author), date: text(v.date), summary: text(v.summary) };
}

function asNoText(v: Rec): NoText | null {
  return typeof v.state === "string" && NO_TEXT.has(v.state) && typeof v.message === "string" ? { state: v.state as NoTextState, message: v.message } : null;
}

export function asBlame(v: unknown): BlameOk | NoText | null {
  if (!isRec(v)) return null;
  if (v.state !== "ok") return asNoText(v);
  if (typeof v.path !== "string" || typeof v.text !== "string" || !Array.isArray(v.rows)) return null;
  const rows = v.rows.map(asRun);
  return rows.every((r): r is BlameRun => r !== null) ? { state: "ok", path: v.path, text: v.text, rows } : null;
}

/** The answer of `conflict`: the file's text with its conflict markers. */
export interface ConflictOk {
  state: "ok";
  path: string;
  text: string;
}

/**
 * How a conflicted path lacks a side, in git's terms (`git status`): deleted in HEAD, on the side
 * merged in, or on both (each renamed it elsewhere, or deleted it); or only one side has the path,
 * added or renamed there (a rename conflict).
 */
export const CONFLICT_HOWS = ["deleted-by-us", "deleted-by-them", "deleted-by-both", "added-by-us", "added-by-them"] as const;
export type ConflictHow = (typeof CONFLICT_HOWS)[number];

/** The answer of `conflict` for a file a side has no file for: no text to choose in. */
export interface ConflictDeleted {
  state: "deleted";
  path: string;
  /** The side with no file there: `ours` HEAD, `theirs` the side merged in. */
  deletedBy: "ours" | "theirs";
  /** How; from `deletedBy` when an older backend did not say (it only answered the first two). */
  how: ConflictHow;
  /** Whether the working folder still has a file at the path, which can be kept. */
  exists: boolean;
  message: string;
}

export function asConflict(v: unknown): ConflictOk | ConflictDeleted | NoText | null {
  if (!isRec(v)) return null;
  if (v.state === "deleted") {
    const side = v.deletedBy;
    if (typeof v.path !== "string" || (side !== "ours" && side !== "theirs") || typeof v.exists !== "boolean" || typeof v.message !== "string") return null;
    const said = CONFLICT_HOWS.find((h) => h === v.how);
    const how = said ?? (side === "ours" ? "deleted-by-us" : "deleted-by-them");
    return { state: "deleted", path: v.path, deletedBy: side, how, exists: v.exists, message: v.message };
  }
  if (v.state !== "ok") return asNoText(v);
  return typeof v.path === "string" && typeof v.text === "string" ? { state: "ok", path: v.path, text: v.text } : null;
}

/** `resolve` that worked: the text was written; `markers` conflicts are still in it. */
export interface Resolved {
  ok: true;
  path: string;
  size: number;
  markers: number;
}

export function asResolved(v: unknown): Resolved | EditRefusal | null {
  if (!isRec(v)) return null;
  if (v.ok === false) return asEditRefusal(v);
  return v.ok === true && typeof v.path === "string" && isNum(v.size) && isNum(v.markers) ? { ok: true, path: v.path, size: v.size, markers: v.markers } : null;
}

function asSide(v: unknown): SideRef | null {
  if (!isRec(v) || typeof v.ref !== "string" || !REFS.has(v.ref) || typeof v.path !== "string" || !numOrNull(v.size ?? null)) return null;
  return { ref: v.ref as SideRef["ref"], path: v.path, size: (v.size as number | null | undefined) ?? null };
}

export function asFileDiff(v: unknown): FileDiff | null {
  if (!isRec(v) || typeof v.path !== "string" || typeof v.side !== "string" || !SIDES.has(v.side)) return null;
  const a = asSide(v.a);
  const b = asSide(v.b);
  if (!a || !b || !isNum(v.added) || !isNum(v.removed) || !isNum(v.maxDiffKB) || typeof v.whitespace !== "string") return null;
  if (typeof v.binary !== "boolean" || typeof v.submodule !== "boolean" || typeof v.tooLarge !== "boolean" || typeof v.noChange !== "boolean") return null;
  const diff: FileDiff = {
    path: v.path,
    side: v.side as DiffSideName,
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
  if (typeof v.from === "string") diff.from = v.from;
  return diff;
}

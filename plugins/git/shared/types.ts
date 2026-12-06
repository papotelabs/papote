// The answers of the Git tab's handlers (backend/src/handlers.rs, changes.rs, sides.rs), and their
// checks: a view draws only from an answer that passed one, so an older or broken backend shows
// "unreadable" rather than drawing half a state.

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

/** Why the repository cannot be read, as `changes` answers it. */
export type RefusedState = "not-repository" | "outside" | "bare" | "git-missing" | "timeout" | "failed";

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

const REFUSED: ReadonlySet<string> = new Set(["not-repository", "outside", "bare", "git-missing", "timeout", "failed"]);
const REFS: ReadonlySet<string> = new Set(["head", "index", "worktree", "empty"]);
const SIDES: ReadonlySet<string> = new Set(["staged", "unstaged", "untracked", "conflict"]);

type Rec = Record<string, unknown>;
const isRec = (v: unknown): v is Rec => typeof v === "object" && v !== null && !Array.isArray(v);
const isNum = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v);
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
    fingerprint: v.fingerprint,
  };
}

/** A write of the pane that was refused: `reason`, the backend's sentence and what goes with it. */
export interface EditRefusal {
  ok: false;
  reason: string;
  message: string;
  /** `commit`, conflicts: the paths. */
  files?: string[];
  /** `commit`, no-identity: `userName` and/or `userEmail`. */
  missing?: string[];
  /** `push`, no-upstream: the branch and the remote it would go to. */
  branch?: string;
  remote?: string;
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

const strings = (v: unknown): string[] | null => (Array.isArray(v) && v.every((s): s is string => typeof s === "string") ? v : null);

/** A refused write, or null when `v` is not one. */
export function asEditRefusal(v: unknown): EditRefusal | null {
  if (!isRec(v) || v.ok !== false || typeof v.reason !== "string" || typeof v.message !== "string") return null;
  const refusal: EditRefusal = { ok: false, reason: v.reason, message: v.message };
  const files = strings(v.files);
  if (files) refusal.files = files;
  const missing = strings(v.missing);
  if (missing) refusal.missing = missing;
  if (typeof v.branch === "string") refusal.branch = v.branch;
  if (typeof v.remote === "string") refusal.remote = v.remote;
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

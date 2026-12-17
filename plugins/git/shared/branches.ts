// The branch switcher's answers (backend/src/branches.rs, switch.rs, fetch.rs; README, "The
// branch switcher's backend"), and their checks: the chip and its dropdown draw only from an
// answer that passed one, so an older or broken backend shows "unreadable", never half a state.

import { asRefusalBase, isNum, isRec, isStr, strings, type RefusalBase } from "./guards.ts";
import { REFUSED_STATES, type RefusedState } from "./types.ts";

/** A merge, rebase, cherry-pick or revert in progress; `step` and `total` for a rebase only. */
export interface Operation {
  kind: string;
  step: number | null;
  total: number | null;
  /** The branch a rebase is rebasing (HEAD is detached meanwhile); null otherwise. */
  branch: string | null;
  /** The local branch a rebase replays onto, when one points at its target; null otherwise. */
  onto: string | null;
}

/** Another worktree that has a branch checked out: a conversation's (`papote`, with its slug) or not. */
export interface Worktree {
  path: string;
  inWorkspace: boolean;
  papote: boolean;
  slug: string | null;
}

export interface LocalBranch {
  name: string;
  current: boolean;
  head: string;
  date: string;
  upstream: string | null;
  upstreamGone: boolean;
  ahead: number | null;
  behind: number | null;
  worktree: Worktree | null;
}

/** A remote branch no local branch stands for. `ref`: `origin/x`. */
export interface RemoteBranch {
  ref: string;
  remote: string;
  name: string;
  date: string;
}

export interface Remote {
  name: string;
  url: string;
  /** ISO time of the last fetch that named it, or null. */
  lastFetch: string | null;
}

export interface BranchesOk {
  state: "ok";
  branch: string | null;
  detached: boolean;
  unborn: boolean;
  head: string | null;
  upstream: string | null;
  ahead: number | null;
  behind: number | null;
  dirty: boolean;
  operation: Operation | null;
  local: LocalBranch[];
  localTotal: number;
  remote: RemoteBranch[];
  remoteTotal: number;
  remotes: Remote[];
}

export type Branches = BranchesOk | { state: RefusedState; message: string };

/** A changed file a refused switch names. */
export interface BlockingFile {
  path: string;
  untracked: boolean;
}

/** A write's refusal: `reason`, the backend's sentence, and what goes with the reason. */
export interface Refusal extends RefusalBase {
  files?: BlockingFile[];
  filesTotal?: number;
  worktree?: Worktree;
  tracks?: boolean;
}

/** A switch, create or track that worked: the branch, git's warning, the list after it. */
export interface Switched {
  ok: true;
  branch: string;
  already?: boolean;
  warning?: string;
  upstream?: string;
  list: Branches | null;
}

/** A fetch that worked: the remote branches new, moved or gone, and the behind counts that changed. */
export interface Fetched {
  ok: true;
  remote: string;
  new: string[];
  updated: string[];
  gone: string[];
  behind: { branch: string; behind: number; was: number | null }[];
  list: Branches | null;
}

const REFUSED: ReadonlySet<string> = new Set(REFUSED_STATES);

/** `v` as a string or null (undefined or null), or undefined when it is neither. */
function strOrNull(v: unknown): string | null | undefined {
  if (v === null || v === undefined) return null;
  return isStr(v) ? v : undefined;
}
/** `v` as a finite number or null (undefined or null), or undefined when it is neither. */
function numOrNull(v: unknown): number | null | undefined {
  if (v === null || v === undefined) return null;
  return isNum(v) ? v : undefined;
}
/** Keeps the rows that pass `check`; null when `v` is not a list or a row fails. */
function rows<T>(v: unknown, check: (r: unknown) => T | null): T[] | null {
  if (!Array.isArray(v)) return null;
  const out = v.map(check);
  return out.every((r): r is T => r !== null) ? out : null;
}

function asOperation(v: unknown): Operation | null | undefined {
  if (v === null || v === undefined) return null;
  if (!isRec(v) || !isStr(v.kind)) return undefined;
  const step = numOrNull(v.step);
  const total = numOrNull(v.total);
  // An answer without them (a refusal's operation, an older backend) has none.
  const branch = strOrNull(v.branch ?? null);
  const onto = strOrNull(v.onto ?? null);
  if (step === undefined || total === undefined || branch === undefined || onto === undefined) return undefined;
  return { kind: v.kind, step, total, branch, onto };
}

export function asWorktree(v: unknown): Worktree | null {
  if (!isRec(v) || !isStr(v.path)) return null;
  const slug = strOrNull(v.slug);
  if (slug === undefined) return null;
  return { path: v.path, inWorkspace: v.inWorkspace === true, papote: v.papote === true, slug };
}

function asLocal(v: unknown): LocalBranch | null {
  if (!isRec(v) || !isStr(v.name) || !isStr(v.head)) return null;
  const upstream = strOrNull(v.upstream);
  const ahead = numOrNull(v.ahead);
  const behind = numOrNull(v.behind);
  if (upstream === undefined || ahead === undefined || behind === undefined) return null;
  const worktree = v.worktree === null || v.worktree === undefined ? null : asWorktree(v.worktree);
  if (v.worktree !== null && v.worktree !== undefined && worktree === null) return null;
  return {
    name: v.name,
    current: v.current === true,
    head: v.head,
    date: isStr(v.date) ? v.date : "",
    upstream,
    upstreamGone: v.upstreamGone === true,
    ahead,
    behind,
    worktree,
  };
}

function asRemoteBranch(v: unknown): RemoteBranch | null {
  if (!isRec(v) || !isStr(v.ref) || !isStr(v.remote) || !isStr(v.name)) return null;
  return { ref: v.ref, remote: v.remote, name: v.name, date: isStr(v.date) ? v.date : "" };
}

function asRemote(v: unknown): Remote | null {
  if (!isRec(v) || !isStr(v.name)) return null;
  const lastFetch = strOrNull(v.lastFetch);
  if (lastFetch === undefined) return null;
  return { name: v.name, url: isStr(v.url) ? v.url : "", lastFetch };
}

export function asBranches(v: unknown): Branches | null {
  if (!isRec(v)) return null;
  if (isStr(v.state) && REFUSED.has(v.state)) return isStr(v.message) ? { state: v.state as RefusedState, message: v.message } : null;
  if (v.state !== "ok") return null;
  const [branch, head, upstream] = [strOrNull(v.branch), strOrNull(v.head), strOrNull(v.upstream)];
  const [ahead, behind] = [numOrNull(v.ahead), numOrNull(v.behind)];
  const operation = asOperation(v.operation);
  if (branch === undefined || head === undefined || upstream === undefined || ahead === undefined || behind === undefined || operation === undefined) return null;
  const [local, remote, remotes] = [rows(v.local, asLocal), rows(v.remote, asRemoteBranch), rows(v.remotes, asRemote)];
  if (!local || !remote || !remotes) return null;
  return {
    state: "ok",
    branch,
    detached: v.detached === true,
    unborn: v.unborn === true,
    head,
    upstream,
    ahead,
    behind,
    dirty: v.dirty === true,
    operation,
    local,
    localTotal: isNum(v.localTotal) ? v.localTotal : local.length,
    remote,
    remoteTotal: isNum(v.remoteTotal) ? v.remoteTotal : remote.length,
    remotes,
  };
}

/** A write's refusal, or null when `v` is not one. */
export function asRefusal(v: unknown): Refusal | null {
  const base = asRefusalBase(v);
  if (base === null || !isRec(v)) return null;
  const refusal: Refusal = base;
  const files = rows(v.files, (f) => (isRec(f) && isStr(f.path) ? { path: f.path, untracked: f.untracked === true } : null));
  if (files) refusal.files = files;
  if (isNum(v.filesTotal)) refusal.filesTotal = v.filesTotal;
  const worktree = asWorktree(v.worktree);
  if (worktree) refusal.worktree = worktree;
  if (typeof v.tracks === "boolean") refusal.tracks = v.tracks;
  return refusal;
}

export function asSwitched(v: unknown): Switched | Refusal | null {
  if (!isRec(v)) return null;
  if (v.ok === false) return asRefusal(v);
  if (v.ok !== true || !isStr(v.branch)) return null;
  const done: Switched = { ok: true, branch: v.branch, list: asBranches(v.list) };
  if (v.already === true) done.already = true;
  if (isStr(v.warning)) done.warning = v.warning;
  if (isStr(v.upstream)) done.upstream = v.upstream;
  return done;
}

/** A pull that worked: how many commits came from the upstream, and how they were joined. */
export interface Pulled {
  ok: true;
  branch: string;
  upstream: string;
  pulled: number;
  made: "fast-forward" | "merge" | "rebase" | null;
  list: Branches | null;
}

export function asPulled(v: unknown): Pulled | Refusal | null {
  if (!isRec(v)) return null;
  if (v.ok === false) return asRefusal(v);
  if (v.ok !== true || !isStr(v.branch) || !isStr(v.upstream) || !isNum(v.pulled)) return null;
  const made = v.made === "fast-forward" || v.made === "merge" || v.made === "rebase" ? v.made : null;
  return { ok: true, branch: v.branch, upstream: v.upstream, pulled: v.pulled, made, list: asBranches(v.list) };
}

export function asFetched(v: unknown): Fetched | Refusal | null {
  if (!isRec(v)) return null;
  if (v.ok === false) return asRefusal(v);
  if (v.ok !== true || !isStr(v.remote)) return null;
  const [added, updated, gone] = [strings(v.new) ?? [], strings(v.updated) ?? [], strings(v.gone) ?? []];
  const behind =
    rows(v.behind, (b) => (isRec(b) && isStr(b.branch) && isNum(b.behind) ? { branch: b.branch, behind: b.behind, was: isNum(b.was) ? b.was : null } : null)) ?? [];
  return { ok: true, remote: v.remote, new: added, updated, gone, behind, list: asBranches(v.list) };
}

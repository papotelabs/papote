// The answers of the Review panel's handlers (backend/src/review.rs): `review.pulls`, `review.open`,
// `review.file` and `review.mark`, and their checks: a view draws only from an answer that passed one.

import { isNum, isRec, isStr } from "./guards.ts";
import { REFUSED_STATES, type RefusedState } from "./types.ts";

/** What is reviewed: a pull request, two refs, or the working folder against the merge base of `base`. */
export type ReviewSource =
  | { kind: "pr"; number: number; /** A base the person chose instead of the pull request's own; its head stays the commit fetched for it. */ base?: string }
  | { kind: "branches"; base: string; head: string; /** The head side also holds the worktree's uncommitted changes. */ uncommitted?: boolean; /** A worktree's slug; absent: the main checkout. */ folder?: string }
  | { kind: "folder"; base: string; /** A worktree's slug; absent: the main checkout. */ folder?: string };

/** A file's review state: never marked, marked and unchanged since, marked but changed since. */
export type ReviewMark = "unreviewed" | "reviewed" | "modified";

const MARKS: readonly string[] = ["unreviewed", "reviewed", "modified"];
const isMark = (v: unknown): v is ReviewMark => typeof v === "string" && MARKS.includes(v);

/** Why there is nothing to review, besides `refused`: a ref missing or refused, no merge base, no commits, one commit whose parent a shallow clone lacks, or the repository's state. */
const NO_REVIEW = new Set<string>(["missing-ref", "bad-ref", "no-merge-base", "no-commits", "shallow", ...REFUSED_STATES]);

/** An answer that is not the review: `refused` (with its `reason`, `not-github` for one) or another state. */
export interface ReviewRefused {
  state: "refused" | "missing-ref" | "bad-ref" | "no-merge-base" | "no-commits" | "shallow" | RefusedState;
  reason?: string;
  message: string;
  which?: "base" | "head";
  /** `shallow`: the commit, whose header is shown all the same. */
  commit?: ReviewCommit;
}

function asRefused(v: Record<string, unknown>): ReviewRefused | null {
  if (!isStr(v.state) || (v.state !== "refused" && !NO_REVIEW.has(v.state)) || !isStr(v.message)) return null;
  const out: ReviewRefused = { state: v.state as ReviewRefused["state"], message: v.message };
  if (isStr(v.reason)) out.reason = v.reason;
  if (v.which === "base" || v.which === "head") out.which = v.which;
  const commit = asCommit(v.commit);
  if (commit !== null) out.commit = commit;
  return out;
}

/** An open pull request, as `review.pulls` lists it. */
export interface Pull {
  number: number;
  title: string;
  author: string;
  head: string;
  base: string;
  draft: boolean;
  url: string;
}

export interface PullsOk {
  state: "ok";
  pulls: Pull[];
  more: boolean;
}

export type Pulls = PullsOk | ReviewRefused;

function asPull(v: unknown): Pull | null {
  if (!isRec(v) || !isNum(v.number) || !isStr(v.title) || !isStr(v.author) || !isStr(v.head) || !isStr(v.base)) return null;
  return { number: v.number, title: v.title, author: v.author, head: v.head, base: v.base, draft: v.draft === true, url: isStr(v.url) ? v.url : "" };
}

export function asPulls(v: unknown): Pulls | null {
  if (!isRec(v)) return null;
  if (v.state !== "ok") return asRefused(v);
  if (!Array.isArray(v.pulls)) return null;
  const pulls = v.pulls.map(asPull);
  if (!pulls.every((p): p is Pull => p !== null)) return null;
  return { state: "ok", pulls, more: v.more === true };
}

/** Why a row is shown folded: a `reviewFold` pattern, a rename with no edit, or a diff above the size limit. */
export interface ReviewFolded {
  reason: "pattern" | "rename" | "large";
  /** The pattern that folded it, for `pattern`. */
  pattern?: string;
}

const FOLD_REASONS: readonly string[] = ["pattern", "rename", "large"];

function asFolded(v: unknown): ReviewFolded | null {
  if (!isRec(v) || !isStr(v.reason) || !FOLD_REASONS.includes(v.reason)) return null;
  const folded: ReviewFolded = { reason: v.reason as ReviewFolded["reason"] };
  if (isStr(v.pattern)) folded.pattern = v.pattern;
  return folded;
}

/** A file of a review: a changed file with its review state and its content identity. */
export interface ReviewRow {
  path: string;
  letter: string;
  from?: string;
  added?: number;
  removed?: number;
  binary?: boolean;
  untracked?: boolean;
  /** Shown collapsed, its diff loaded on demand; absent when not folded. */
  folded?: ReviewFolded;
  review: ReviewMark;
  id: string;
  reviewedAt?: string | number;
}

export interface ReviewCounts {
  unreviewed: number;
  reviewed: number;
  modified: number;
}

/** The one commit a review shows (its head against its first parent, or the first commit against nothing). */
export interface ReviewCommit {
  hash: string;
  short: string;
  /** The parents' full hashes, the first first: none for the first commit, two or more for a merge. */
  parents: string[];
  author: string;
  date: string;
  subject: string;
  /** The message after its subject, maybe empty. */
  body: string;
}

export interface ReviewOk {
  state: "ok";
  key: string;
  base: { ref: string };
  head: { ref: string };
  files: ReviewRow[];
  counts: ReviewCounts;
  total: number;
  truncated: boolean;
  /** git's own list was cut: there are files neither `files` nor `total` counts. */
  more: boolean;
  pull?: Pull;
  commit?: ReviewCommit;
}

function asCommit(v: unknown): ReviewCommit | null {
  if (!isRec(v) || !isStr(v.hash) || !isStr(v.short) || !isStr(v.author) || !isStr(v.date) || !isStr(v.subject)) return null;
  const parents = Array.isArray(v.parents) && v.parents.every(isStr) ? v.parents : null;
  if (parents === null) return null;
  return { hash: v.hash, short: v.short, parents, author: v.author, date: v.date, subject: v.subject, body: isStr(v.body) ? v.body : "" };
}

export type Review = ReviewOk | ReviewRefused;

function asRow(v: unknown): ReviewRow | null {
  if (!isRec(v) || !isStr(v.path) || !isStr(v.letter) || !isMark(v.review)) return null;
  const row: ReviewRow = { path: v.path, letter: v.letter, review: v.review, id: isStr(v.id) ? v.id : "" };
  if (isStr(v.from)) row.from = v.from;
  if (isNum(v.added)) row.added = v.added;
  if (isNum(v.removed)) row.removed = v.removed;
  if (v.binary === true) row.binary = true;
  if (v.untracked === true) row.untracked = true;
  const folded = asFolded(v.folded);
  if (folded !== null) row.folded = folded;
  if (isStr(v.reviewedAt) || isNum(v.reviewedAt)) row.reviewedAt = v.reviewedAt;
  return row;
}

const refOf = (v: unknown): { ref: string } => ({ ref: isRec(v) && isStr(v.ref) ? v.ref : "" });

export function asReview(v: unknown): Review | null {
  if (!isRec(v)) return null;
  if (v.state !== "ok") return asRefused(v);
  if (!isStr(v.key) || !Array.isArray(v.files) || !isRec(v.counts) || !isNum(v.total)) return null;
  const { unreviewed, reviewed, modified } = v.counts;
  if (!isNum(unreviewed) || !isNum(reviewed) || !isNum(modified)) return null;
  const files = v.files.map(asRow);
  if (!files.every((r): r is ReviewRow => r !== null)) return null;
  const out: ReviewOk = { state: "ok", key: v.key, base: refOf(v.base), head: refOf(v.head), files, counts: { unreviewed, reviewed, modified }, total: v.total, truncated: v.truncated === true, more: v.more === true };
  const pull = asPull(v.pull);
  if (pull !== null) out.pull = pull;
  const commit = asCommit(v.commit);
  if (commit !== null) out.commit = commit;
  return out;
}

/** One side of a reviewed file: a commit's blob, the working file, or nothing. */
export interface ReviewSide {
  ref: "commit" | "worktree" | "empty";
  commit?: string;
  path: string;
  size: number | null;
}

/** `review.file`: what one file's diff compares, plus its review state. */
export interface ReviewFile {
  path: string;
  from?: string;
  a: ReviewSide;
  b: ReviewSide;
  added: number;
  removed: number;
  binary: boolean;
  submodule: boolean;
  tooLarge: boolean;
  maxDiffKB: number;
  whitespace: string;
  noChange: boolean;
  review: ReviewMark;
  id: string;
}

function asSide(v: unknown): ReviewSide | null {
  if (!isRec(v) || (v.ref !== "commit" && v.ref !== "worktree" && v.ref !== "empty") || !isStr(v.path)) return null;
  if (v.ref === "commit" && !isStr(v.commit)) return null;
  const side: ReviewSide = { ref: v.ref, path: v.path, size: isNum(v.size) ? v.size : null };
  if (isStr(v.commit)) side.commit = v.commit;
  return side;
}

export function asReviewFile(v: unknown): ReviewFile | ReviewRefused | null {
  if (!isRec(v)) return null;
  if (isStr(v.state) && v.state !== "ok") return asRefused(v);
  if (!isStr(v.path) || !isStr(v.whitespace) || !isMark(v.review)) return null;
  const [a, b] = [asSide(v.a), asSide(v.b)];
  if (!a || !b || !isNum(v.added) || !isNum(v.removed) || !isNum(v.maxDiffKB)) return null;
  if (typeof v.binary !== "boolean" || typeof v.submodule !== "boolean" || typeof v.tooLarge !== "boolean" || typeof v.noChange !== "boolean") return null;
  const file: ReviewFile = {
    path: v.path,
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
    review: v.review,
    id: isStr(v.id) ? v.id : "",
  };
  if (isStr(v.from)) file.from = v.from;
  return file;
}

/** `review.mark`: the file's state now, or the refusal (the marks could not be kept). */
export type Marked = { state: "ok"; path: string; review: ReviewMark } | ReviewRefused;

export function asMarked(v: unknown): Marked | null {
  if (!isRec(v)) return null;
  if (v.state !== "ok") return asRefused(v);
  if (!isStr(v.path) || !isMark(v.review)) return null;
  return { state: "ok", path: v.path, review: v.review };
}

/** A review the person began (`review.started`): its key, its source, the files marked and the newest mark (`at` in Unix seconds, null when not kept). */
export interface StartedReview {
  key: string;
  source: ReviewSource;
  viewed: number;
  last: { path: string; at: number | null };
}

export interface StartedOk {
  state: "ok";
  reviews: StartedReview[];
  more: boolean;
}

function asStartedRow(v: unknown): StartedReview | null {
  if (!isRec(v) || !isStr(v.key) || !isNum(v.viewed) || !isRec(v.last) || !isStr(v.last.path)) return null;
  const source = asSource(v.source);
  if (source === null) return null;
  return { key: v.key, source, viewed: v.viewed, last: { path: v.last.path, at: isNum(v.last.at) ? v.last.at : null } };
}

/** `review.started`; a row this view cannot read is left out, never the whole list. */
export function asStarted(v: unknown): StartedOk | null {
  if (!isRec(v) || v.state !== "ok" || !Array.isArray(v.reviews)) return null;
  return { state: "ok", reviews: v.reviews.map(asStartedRow).filter((r): r is StartedReview => r !== null), more: v.more === true };
}

/** `review.ahead`: how many commits each branch has that `base` has not; `failed` when git could not count them (an older git, a base it does not know, out of time). */
export type Ahead = { state: "ok"; base: string; ahead: ReadonlyMap<string, number> } | { state: "failed"; message: string };

export function asAhead(v: unknown): Ahead | null {
  if (!isRec(v)) return null;
  if (v.state === "failed") return { state: "failed", message: isStr(v.message) ? v.message : "" };
  if (v.state !== "ok" || !isStr(v.base) || !isRec(v.ahead)) return null;
  // A Map: a branch may be named anything an object's key would trip on.
  const ahead = new Map(Object.entries(v.ahead).filter((e): e is [string, number] => isNum(e[1])));
  return { state: "ok", base: v.base, ahead };
}

/** A source as the address and the kept choice spell it: a plain record of strings. */
export function asSource(v: unknown): ReviewSource | null {
  if (!isRec(v)) return null;
  if (v.kind === "pr" && isNum(v.number) && v.number >= 1) {
    if (v.base === undefined) return { kind: "pr", number: v.number };
    // A base that is no ref names no review: never the pull request on its own base in its place.
    return isStr(v.base) && /^[^-\s]\S*$/.test(v.base) ? { kind: "pr", number: v.number, base: v.base } : null;
  }
  const folder = isStr(v.folder) && v.folder !== "" ? { folder: v.folder } : {};
  if (v.kind === "branches" && isStr(v.base) && isStr(v.head) && v.base !== "" && v.head !== "") return { kind: "branches", base: v.base, head: v.head, ...(v.uncommitted === true ? { uncommitted: true } : {}), ...folder };
  if (v.kind === "folder" && isStr(v.base) && v.base !== "") return { kind: "folder", base: v.base, ...folder };
  return null;
}

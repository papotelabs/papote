// The Review panel's logic, without the view: what is reviewed (a source), its address in the
// Git tab, the tree of its files and its counts. A source is kept with the folder it reads: a
// Folder source names a worktree (`null`: the main checkout), the other two read the folder the
// view looks at.

import { workspaceLink, type ChoiceOption, type Outcome } from "@papote/plugin/view";
import type { BranchesOk } from "../shared/branches.ts";
import { asSource, type ReviewCounts, type ReviewFile, type ReviewOk, type ReviewRefused, type ReviewRow, type ReviewSource } from "../shared/review.ts";
import type { ChangeRow, ChangesOk } from "../shared/types.ts";
import { treeRows, type TreeRow } from "./changeTree.ts";

/** The `viewState` key of the last source picked. */
export const SOURCE_KEY = "review.source";

/**
 * What the panel and the tab read: a source. The worktree it reads is the source's own `folder`;
 * `folder` here is only what an older kept choice named for a Folder source (`readKept` moves it into
 * the source), so it is null in every target read now.
 */
export interface ReviewTarget {
  source: ReviewSource;
  folder: string | null;
}

/** The worktree a source reads (its slug); null: the main checkout, or the folder the view looks at. */
export function sourceFolder(source: ReviewSource): string | null {
  return source.kind === "pr" ? null : (source.folder ?? null);
}

/** A kept choice read back: its source (an older choice's folder moved into it); null when it is not one. */
export function readKept(kept: unknown): ReviewTarget | null {
  if (typeof kept !== "object" || kept === null) return null;
  const { source, folder } = kept as { source?: unknown; folder?: unknown };
  const read = asSource(source);
  if (read === null) return null;
  if (read.kind === "folder" && read.folder === undefined && typeof folder === "string" && folder !== "") return { source: { ...read, folder }, folder: null };
  return { source: read, folder: null };
}

/** The Review pane's key in the address (`?pane=<plugin>:<id>`, plugin.json's `shell.pane`). */
const REVIEW_PANE = "git:review";

/**
 * The tab's own query of a review: its source. The backend writes the same for a card's See diff
 * and a conversation's menu (`show::route`; `test/fixtures/reviewRoutes.json` ties the two).
 */
export function reviewQuery(target: ReviewTarget): Record<string, string> {
  const { source } = target;
  const query: Record<string, string> = { view: "review", kind: source.kind };
  if (source.kind === "pr") Object.assign(query, { number: String(source.number) }, source.base === undefined ? {} : { base: source.base });
  else if (source.kind === "branches") Object.assign(query, { base: source.base, head: source.head });
  else Object.assign(query, { base: source.base });
  if (source.kind === "branches" && source.uncommitted === true) query.uncommitted = "1";
  const folder = sourceFolder(source);
  if (folder !== null) query.folder = folder;
  return query;
}

/** A file's path as the address spells it: its segments (none for the review's list). */
export function pathSegments(path: string): string[] {
  return path.split("/").filter((s) => s !== "");
}

/**
 * The tab's address of a reviewed file (its list when `path` is empty): the source in the query,
 * and the Review pane kept open (a route without `pane` shows the tab's first pane, Changes).
 */
export function reviewHref(target: ReviewTarget, path = "", fromHistory = false): string {
  return workspaceLink(["git", ...pathSegments(path)], { ...reviewQuery(target), ...historyMark(fromHistory), pane: REVIEW_PANE });
}

/**
 * The query mark of a review the History opened (`from=history`), kept by every address the
 * screen writes for it, so that a Review pane mounted later does not keep it as the person's pick.
 */
export function historyMark(fromHistory: boolean): Record<string, string> {
  return fromHistory ? { from: FROM_HISTORY } : {};
}

/** git's empty tree, in a SHA-1 and a SHA-256 repository: the base of a first commit (the backend's `compare::EMPTY_TREES`). */
export const EMPTY_TREES = ["4b825dc642cb6eb9a060e54bf8d69288fbee4904", "6ef19b41225c5369f1c104d45d8d85efa9b057b53b14b4b9b939dd74decc5321"] as const;

/** The query mark of a commit the History opened: the Review pane shows it without keeping it as the person's pick. */
export const FROM_HISTORY = "history";

/** One commit's review: against its first parent, or, for the first commit, against the empty tree of its hash's format. */
export function commitTarget(hash: string, parents: readonly string[]): ReviewTarget {
  const base = parents[0] ?? (hash.length === 64 ? EMPTY_TREES[1] : EMPTY_TREES[0]);
  return { source: { kind: "branches", base, head: hash }, folder: null };
}

/** The Review screen on one commit, as the History opens it (`from=history`). */
export function commitHref(hash: string, parents: readonly string[]): string {
  return reviewHref(commitTarget(hash, parents), "", true);
}

/** A full commit hash (40 hex digits, 64 for SHA-256) as the screen shows it: its first 7. Any other name as it is. */
export function shortRef(name: string): string {
  return /^(?:[0-9a-f]{40}|[0-9a-f]{64})$/.test(name) ? name.slice(0, 7) : name;
}

/** A target read from the tab's query; null when it does not name one. */
export function readTarget(query: Record<string, unknown>): ReviewTarget | null {
  const number = typeof query.number === "string" ? Number(query.number) : Number.NaN;
  const source = asSource({ kind: query.kind, number, base: query.base, head: query.head, folder: query.folder, uncommitted: query.uncommitted === "1" });
  return source === null ? null : { source, folder: null };
}

/** Whether two sources are the same review. */
export function sameTarget(a: ReviewTarget | null, b: ReviewTarget | null): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/** The branches a picker offers: local ones first, then remote ones, each once. */
export function branchOptions(b: BranchesOk): ChoiceOption[] {
  const names = [...b.local.map((l) => l.name), ...b.remote.map((r) => r.ref)];
  return [...new Set(names)].map((name) => ({ value: name, label: name }));
}

/** The branch a Folder or Branches source starts from: the default branch when the list has one. */
export function defaultBase(b: BranchesOk): string {
  const names = b.local.map((l) => l.name);
  return ["main", "master", "develop"].find((n) => names.includes(n)) ?? b.branch ?? names[0] ?? "";
}

/**
 * The rows of the files' tree: the Changes tree's (`treeRows`, compact folders included) for
 * one group, without the group's own row. A file's key is `file:unstaged:<path>`.
 */
export function reviewRows(files: readonly ReviewRow[], collapsed: ReadonlySet<string>, locale: string, compact: boolean): TreeRow[] {
  const rows: ChangeRow[] = files.map((f) => ({ path: f.path, letter: f.letter }));
  const changes: ChangesOk = {
    state: "ok",
    top: "",
    branch: null,
    head: null,
    detached: false,
    unborn: false,
    upstream: null,
    ahead: null,
    behind: null,
    operation: null,
    conflicts: [],
    staged: [],
    unstaged: rows,
    untracked: [],
    files: rows.length,
    matched: rows.length,
    listed: rows.length,
    max: rows.length,
    truncated: false,
    fingerprint: "",
  };
  return treeRows(changes, collapsed, { conflict: "", staged: "", unstaged: "", untracked: "" }, locale, compact)
    .filter((r) => r.kind !== "group")
    .map((r) => ({ ...r, depth: r.depth - 1 }));
}

/** `reviewed` of `total`: the reviewed files, and the modified ones that are not. */
export function progress(counts: ReviewCounts): { reviewed: number; total: number; modified: number } {
  return { reviewed: counts.reviewed, total: counts.reviewed + counts.unreviewed + counts.modified, modified: counts.modified };
}

/** The counts after `path` changed from `was` to `now`. */
export function recount(counts: ReviewCounts, was: ReviewRow["review"], now: ReviewRow["review"]): ReviewCounts {
  const next = { ...counts };
  next[was] -= 1;
  next[now] += 1;
  return next;
}

/**
 * The file `read` is what the backend now knows of the row of `path` (a Folder review's file can
 * change after `review.open`): the row and the counts of `state` follow. True when the row changed.
 */
export function reconcileRow(state: ReviewOk | null, path: string, read: Outcome<ReviewFile | ReviewRefused>): boolean {
  const row = state?.files.find((f) => f.path === path);
  if (state === null || row === undefined || !read.ok || !("a" in read.value)) return false;
  const f = read.value;
  if (row.id === f.id && row.review === f.review) return false;
  if (row.review !== f.review) state.counts = recount(state.counts, row.review, f.review);
  row.id = f.id;
  row.review = f.review;
  return true;
}

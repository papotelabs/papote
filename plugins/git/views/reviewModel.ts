// The Review panel's logic, without the view: what is reviewed (a source), its address in the
// Git tab, the tree of its files and its counts. A source is kept with the folder it reads: a
// Folder source names a worktree (`null`: the main checkout), the other two read the folder the
// view looks at.

import { workspaceLink, type ChoiceOption } from "@papote/plugin/view";
import type { BranchesOk } from "../shared/branches.ts";
import { asSource, type ReviewCounts, type ReviewRow, type ReviewSource } from "../shared/review.ts";
import type { ChangeRow, ChangesOk } from "../shared/types.ts";
import type { WorktreesOk } from "../shared/worktrees.ts";
import { treeRows, type TreeRow } from "./changeTree.ts";

/** The `viewState` key of the last source picked. */
export const SOURCE_KEY = "review.source";

/** What the panel and the tab read: a source, and the worktree a Folder source reads. */
export interface ReviewTarget {
  source: ReviewSource;
  folder: string | null;
}

export type ReviewMode = ReviewSource["kind"];

/** A kept choice read back: its source, its folder; null when it is not one. */
export function readKept(kept: unknown): ReviewTarget | null {
  if (typeof kept !== "object" || kept === null) return null;
  const { source, folder } = kept as { source?: unknown; folder?: unknown };
  const read = asSource(source);
  return read === null ? null : { source: read, folder: typeof folder === "string" && folder !== "" ? folder : null };
}

/** The Review pane's key in the address (`?pane=<plugin>:<id>`, plugin.json's `shell.pane`). */
const REVIEW_PANE = "git:review";

/**
 * The tab's address of a reviewed file (its list when `path` is empty): the source in the query,
 * and the Review pane kept open (a route without `pane` shows the tab's first pane, Changes).
 */
export function reviewHref(target: ReviewTarget, path = ""): string {
  const { source } = target;
  const query: Record<string, string> = { view: "review", kind: source.kind };
  if (source.kind === "pr") query.number = String(source.number);
  else if (source.kind === "branches") Object.assign(query, { base: source.base, head: source.head });
  else Object.assign(query, { base: source.base });
  if (source.kind === "folder" && target.folder !== null) query.folder = target.folder;
  query.pane = REVIEW_PANE;
  return workspaceLink(["git", ...(path === "" ? [] : path.split("/"))], query);
}

/** A target read from the tab's query; null when it does not name one. */
export function readTarget(query: Record<string, unknown>): ReviewTarget | null {
  const number = typeof query.number === "string" ? Number(query.number) : Number.NaN;
  const source = asSource({ kind: query.kind, number, base: query.base, head: query.head });
  if (source === null) return null;
  return { source, folder: source.kind === "folder" && typeof query.folder === "string" && query.folder !== "" ? query.folder : null };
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

/** The worktrees a Folder source can read: the main checkout (`null`) and each conversation's that is there. */
export function folderChoices(trees: WorktreesOk | null, mainLabel: string): { slug: string | null; label: string }[] {
  const rows = (trees?.worktrees ?? []).filter((r) => r.slug !== null && !r.gone).map((r) => ({ slug: r.slug, label: r.title ?? r.branch ?? r.slug ?? "" }));
  return [{ slug: null, label: mainLabel }, ...rows];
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

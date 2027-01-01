// The views' side of the backend (backend/src/handlers.rs): each handler called, its answer
// checked (shared/types.ts) before anything is drawn from it. A failure is the backend's own
// sentence, shown as it is.

import { ask as askBackend, type Outcome } from "@papote/plugin/view";
import { asCompare, asCompareFile, type Compare, type CompareFile } from "../shared/compare.ts";
import { asBranches, type Branches } from "../shared/branches.ts";
import { asAhead, asMarked, asPulls, asReview, asReviewFile, asStarted, type Ahead, type Marked, type Pulls, type Review, type ReviewFile, type ReviewRefused, type ReviewSource, type StartedOk } from "../shared/review.ts";
import { asWorktrees, type Worktrees } from "../shared/worktrees.ts";
import { withFolder } from "./folder.ts";
import {
  asBlame,
  asChanges,
  asCommitted,
  asConflict,
  asFileDiff,
  asHistory,
  asPushed,
  asResolved,
  asStaged,
  type BlameOk,
  type Changes,
  type Committed,
  type ConflictDeleted,
  type ConflictOk,
  type DiffSideName,
  type EditRefusal,
  type FileDiff,
  type History,
  type NoText,
  type Pushed,
  type Resolved,
  type Staged,
} from "../shared/types.ts";

/** What `stage` and `unstage` act on: paths, or everything. */
export type EditTarget = { paths: string[] } | { all: true };

/** How a call ended: its checked value, or why not (the SDK's `Outcome`). */
export type { Outcome };

/** Every call names the folder looked at (`folder.ts`). */
function ask<T>(handler: string, args: Record<string, unknown>, check: (v: unknown) => T | null, unreadable: string): Promise<Outcome<T>> {
  return askBackend(handler, withFolder(args), check, unreadable);
}

/** `args` naming the worktree `folder` (null: the main checkout), whichever folder the view looks at. */
export function inFolder<T extends Record<string, unknown>>(args: T, folder: string | null): T & { folder?: string } {
  return folder === null ? args : { ...args, folder };
}

/**
 * A review call's folder: a source that names its worktree carries it (`source.folder`, the call adds
 * none); a Folder source without one reads `folder`; the others read the folder the view looks at.
 */
export function reviewFolder<T extends Record<string, unknown>>(args: T & { source: ReviewSource }, folder: string | null): T & { folder?: string } {
  const { source } = args;
  if (source.kind !== "pr" && source.folder !== undefined) return args;
  return source.kind === "folder" ? inFolder(args, folder) : withFolder(args);
}

export class Backend {
  private readonly unreadable: string;

  constructor(unreadable: string) {
    this.unreadable = unreadable;
  }

  changes(filter = ""): Promise<Outcome<Changes>> {
    return ask("changes", filter === "" ? {} : { filter }, asChanges, this.unreadable);
  }

  /** `stage`: the paths, or everything. A refusal is an answer (`ok: false`), not a failed call. */
  stage(target: EditTarget): Promise<Outcome<Staged | EditRefusal>> {
    return ask("stage", { ...target }, asStaged, this.unreadable);
  }

  unstage(target: EditTarget): Promise<Outcome<Staged | EditRefusal>> {
    return ask("unstage", { ...target }, asStaged, this.unreadable);
  }

  commit(message: string, amend: boolean): Promise<Outcome<Committed | EditRefusal>> {
    return ask("commit", amend ? { message, amend } : { message }, asCommitted, this.unreadable);
  }

  push(setUpstream: boolean): Promise<Outcome<Pushed | EditRefusal>> {
    return ask("push", setUpstream ? { setUpstream } : {}, asPushed, this.unreadable);
  }

  /** A page of the log: `skip` commits left out, at most `limit` (else the setting), of the history of `path` when given. */
  history(skip: number, path = "", limit?: number): Promise<Outcome<History>> {
    const args: Record<string, unknown> = { skip };
    if (path !== "") args.path = path;
    if (limit !== undefined) args.limit = limit;
    return ask("history", args, asHistory, this.unreadable);
  }

  blame(path: string): Promise<Outcome<BlameOk | NoText>> {
    return ask("blame", { path }, asBlame, this.unreadable);
  }

  conflict(path: string): Promise<Outcome<ConflictOk | ConflictDeleted | NoText>> {
    return ask("conflict", { path }, asConflict, this.unreadable);
  }

  /** `resolve` with `delete`: deletes a file one side deleted, which marks its conflict resolved. */
  resolveDeleted(path: string): Promise<Outcome<Resolved | EditRefusal>> {
    return ask("resolve", { path, delete: true }, asResolved, this.unreadable);
  }

  /** `resolve`: writes the text the person chose over the conflicted file; it stages nothing. */
  resolve(path: string, text: string): Promise<Outcome<Resolved | EditRefusal>> {
    return ask("resolve", { path, text }, asResolved, this.unreadable);
  }

  /** `compare`: the files changed from the merge base of `base` and `head` to `head`. */
  compare(base: string, head: string): Promise<Outcome<Compare>> {
    return ask("compare", { base, head }, asCompare, this.unreadable);
  }

  /** `compare.file`: one file's sides between two full hashes (the merge base and the head). */
  compareFile(base: string, head: string, path: string, from: string | undefined, whitespace: string | null): Promise<Outcome<CompareFile>> {
    const args: Record<string, unknown> = { base, head, path };
    if (from !== undefined) args.from = from;
    if (whitespace !== null) args.whitespace = whitespace;
    return ask("compare.file", args, asCompareFile, this.unreadable);
  }

  /** `worktrees`: the main checkout and each worktree, whichever folder is looked at (the Review panel's picker). */
  worktrees(): Promise<Outcome<Worktrees>> {
    return askBackend("worktrees", {}, asWorktrees, this.unreadable);
  }

  /** `worktrees` with `only`: the main checkout and the worktree `only` names, whichever folder is looked at; one `git status`, not one per worktree. */
  worktree(only: string): Promise<Outcome<Worktrees>> {
    return askBackend("worktrees", { only }, asWorktrees, this.unreadable);
  }

  /** `branches`: the local and remote branches, for the Review panel's pickers. */
  branches(): Promise<Outcome<Branches>> {
    return ask("branches", {}, asBranches, this.unreadable);
  }

  /** `review.started`: the reviews begun, newest mark first, whichever folder is looked at (the marks are the repository's). */
  reviewStarted(): Promise<Outcome<StartedOk>> {
    return askBackend("review.started", {}, asStarted, this.unreadable);
  }

  /** `review.ahead`: how many commits each branch of the folder looked at has that `base` has not, for the Review pane's Branches rows. */
  reviewAhead(base: string): Promise<Outcome<Ahead>> {
    return ask("review.ahead", { base }, asAhead, this.unreadable);
  }

  /** `changes` of the main checkout, whichever folder the view looks at: its uncommitted files for the Review pane's list. */
  mainChanges(): Promise<Outcome<Changes>> {
    return askBackend("changes", {}, asChanges, this.unreadable);
  }

  /** `review.pulls`: the open pull requests of the repository's GitHub remote. */
  reviewPulls(): Promise<Outcome<Pulls>> {
    return ask("review.pulls", {}, asPulls, this.unreadable);
  }

  /**
   * `review.open`: the source's files with their review states; `folder` is the worktree a Folder source reads
   * (null: the main checkout). `path`: the file the screen opens on, which the list then holds even past its limit.
   */
  reviewOpen(source: ReviewSource, folder: string | null, path: string | null = null): Promise<Outcome<Review>> {
    const args: Record<string, unknown> & { source: ReviewSource } = path === null ? { source } : { source, path };
    return askBackend("review.open", reviewFolder(args, folder), asReview, this.unreadable);
  }

  /** `review.file`: one file's sides, with its review state. */
  reviewFile(source: ReviewSource, folder: string | null, path: string, from: string | undefined, whitespace: string | null): Promise<Outcome<ReviewFile | ReviewRefused>> {
    const args: Record<string, unknown> & { source: ReviewSource } = { source, path };
    if (from !== undefined) args.from = from;
    if (whitespace !== null) args.whitespace = whitespace;
    return askBackend("review.file", reviewFolder(args, folder), asReviewFile, this.unreadable);
  }

  /** `review.mark`: marks a file Reviewed, or takes the mark off. `id` is the identity shown: the backend refuses a mark when the file is another now. */
  reviewMark(source: ReviewSource, folder: string | null, path: string, reviewed: boolean, id: string): Promise<Outcome<Marked>> {
    const args: Record<string, unknown> & { source: ReviewSource } = { source, path, reviewed };
    if (id !== "") args.id = id;
    return askBackend("review.mark", reviewFolder(args, folder), asMarked, this.unreadable);
  }

  file(path: string, side: DiffSideName, from: string | undefined, whitespace: string | null): Promise<Outcome<FileDiff>> {
    const args: Record<string, unknown> = { path, side };
    if (from !== undefined) args.from = from;
    if (whitespace !== null) args.whitespace = whitespace;
    return ask("file", args, asFileDiff, this.unreadable);
  }
}

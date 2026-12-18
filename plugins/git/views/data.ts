// The views' side of the backend (backend/src/handlers.rs): each handler called, its answer
// checked (shared/types.ts) before anything is drawn from it. A failure is the backend's own
// sentence, shown as it is.

import { ask as askBackend, type Outcome } from "@papote/plugin/view";
import { asCompare, asCompareFile, type Compare, type CompareFile } from "../shared/compare.ts";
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

  /** A page of the log: `skip` commits left out, at most `limit`, of the history of `path` when given. */
  history(skip: number, path = ""): Promise<Outcome<History>> {
    return ask("history", path === "" ? { skip } : { skip, path }, asHistory, this.unreadable);
  }

  blame(path: string): Promise<Outcome<BlameOk | NoText>> {
    return ask("blame", { path }, asBlame, this.unreadable);
  }

  conflict(path: string): Promise<Outcome<ConflictOk | NoText>> {
    return ask("conflict", { path }, asConflict, this.unreadable);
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

  /** `worktrees` with `only`: the main checkout and the worktree `only` names, whichever folder is looked at; one `git status`, not one per worktree. */
  worktree(only: string): Promise<Outcome<Worktrees>> {
    return askBackend("worktrees", { only }, asWorktrees, this.unreadable);
  }

  file(path: string, side: DiffSideName, from: string | undefined, whitespace: string | null): Promise<Outcome<FileDiff>> {
    const args: Record<string, unknown> = { path, side };
    if (from !== undefined) args.from = from;
    if (whitespace !== null) args.whitespace = whitespace;
    return ask("file", args, asFileDiff, this.unreadable);
  }
}

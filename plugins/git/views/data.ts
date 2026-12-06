// The views' side of the backend (backend/src/handlers.rs): each handler called, its answer
// checked (shared/types.ts) before anything is drawn from it. A failure is the backend's own
// sentence, shown as it is.

import { call } from "@papote/plugin/view";
import {
  asChanges,
  asCommitted,
  asFileDiff,
  asPushed,
  asStaged,
  type Changes,
  type Committed,
  type DiffSideName,
  type EditRefusal,
  type FileDiff,
  type Pushed,
  type Staged,
} from "../shared/types.ts";

/** What `stage` and `unstage` act on: paths, or everything. */
export type EditTarget = { paths: string[] } | { all: true };

/** How a call ended: its checked value, or why not. */
export type Outcome<T> = { ok: true; value: T } | { ok: false; reason: string };

async function ask<T>(handler: string, args: Record<string, unknown>, check: (v: unknown) => T | null, unreadable: string): Promise<Outcome<T>> {
  try {
    const value = check(await call(handler, args));
    return value === null ? { ok: false, reason: unreadable } : { ok: true, value };
  } catch (e) {
    return { ok: false, reason: e instanceof Error ? e.message : String(e) };
  }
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

  file(path: string, side: DiffSideName, from: string | undefined, whitespace: string | null): Promise<Outcome<FileDiff>> {
    const args: Record<string, unknown> = { path, side };
    if (from !== undefined) args.from = from;
    if (whitespace !== null) args.whitespace = whitespace;
    return ask("file", args, asFileDiff, this.unreadable);
  }
}

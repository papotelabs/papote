// The views' side of the backend (backend/src/handlers.rs): each handler called, its answer
// checked (shared/types.ts) before anything is drawn from it. A failure is the backend's own
// sentence, shown as it is.

import { call } from "@papote/plugin/view";
import { asChanges, asFileDiff, type Changes, type DiffSideName, type FileDiff } from "../shared/types.ts";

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

  file(path: string, side: DiffSideName, from: string | undefined, whitespace: string | null): Promise<Outcome<FileDiff>> {
    const args: Record<string, unknown> = { path, side };
    if (from !== undefined) args.from = from;
    if (whitespace !== null) args.whitespace = whitespace;
    return ask("file", args, asFileDiff, this.unreadable);
  }
}

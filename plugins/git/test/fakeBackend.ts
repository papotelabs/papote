// A stand-in for Git's backend (backend/src/handlers.rs): answers `changes` and `file` from what the
// test sets, as the real handlers shape them, and counts the calls.

import type { ChangeRow, Changes, ChangesOk, FileDiff } from "../shared/types.ts";
import type { Handler } from "./fakeShell.ts";

export function ok(rows: Partial<Pick<ChangesOk, "conflicts" | "staged" | "unstaged" | "untracked">> = {}, more: Partial<ChangesOk> = {}): ChangesOk {
  const groups = { conflicts: [], staged: [], unstaged: [], untracked: [], ...rows };
  const files = new Set([...groups.conflicts, ...groups.staged, ...groups.unstaged, ...groups.untracked].map((r: ChangeRow) => r.path)).size;
  return {
    state: "ok",
    top: "C:/projects/papote",
    branch: "main",
    head: "4e1c2a9",
    detached: false,
    unborn: false,
    upstream: "origin/main",
    ahead: 2,
    behind: null,
    operation: null,
    ...groups,
    files,
    matched: files,
    listed: files,
    max: 5000,
    truncated: false,
    fingerprint: "f1",
    ...more,
  };
}

export function fileDiff(path: string, more: Partial<FileDiff> = {}): FileDiff {
  return {
    path,
    side: "unstaged",
    a: { ref: "index", path, size: 10 },
    b: { ref: "worktree", path, size: 12 },
    added: 3,
    removed: 1,
    binary: false,
    submodule: false,
    tooLarge: false,
    maxDiffKB: 512,
    whitespace: "all",
    noChange: false,
    ...more,
  };
}

export class FakeBackend {
  changes: Changes = ok();
  files = new Map<string, FileDiff>();
  filters: string[] = [];

  handlers(): Record<string, Handler> {
    return {
      changes: (args) => {
        this.filters.push(typeof args.filter === "string" ? args.filter : "");
        return this.changes;
      },
      file: (args) => {
        const found = this.files.get(`${String(args.side)}:${String(args.path)}`);
        if (!found) throw new Error(`no change of ${String(args.path)}`);
        return { ...found, whitespace: typeof args.whitespace === "string" ? args.whitespace : found.whitespace };
      },
    };
  }
}

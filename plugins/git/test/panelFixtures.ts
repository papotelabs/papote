// The answers the Dashboard panels' tests (panelModel.test.ts, panels.test.ts) build on.

import type { PullSummary } from "../shared/pulls.ts";
import type { ChangeRow, ChangesOk, HistoryCommit } from "../shared/types.ts";
import type { WorktreeRow } from "../shared/worktrees.ts";

export const rows = (n: number, letter = "M"): ChangeRow[] => Array.from({ length: n }, (_, i) => ({ path: `f${i}`, letter }));

export function changes(more: Partial<ChangesOk> = {}): ChangesOk {
  return {
    state: "ok", top: "/ws", branch: "main", head: "4e1c2a9", detached: false, unborn: false, upstream: "origin/main", ahead: 0, behind: 0,
    operation: null, conflicts: [], staged: [], unstaged: [], untracked: [], files: 0, matched: 0, listed: 0, max: 5000, truncated: false,
    fingerprint: "f1", ...more,
  };
}

export function commit(i: number, date = "2026-12-18T10:00:00+01:00"): HistoryCommit {
  return { hash: `h${i}`, short: `s${i}`, parents: [], author: "Ada", date, subject: `S${i}`, refs: [] };
}

export function pull(more: Partial<PullSummary> = {}): PullSummary {
  const number = more.number ?? 7;
  return { number, title: "Fix the runner", author: "bob", url: `https://github.com/ada/x/pull/${number}`, draft: false, checks: "passing", unresolved: 0, threadsMore: false, ...more };
}

export function wtRow(more: Partial<WorktreeRow> = {}): WorktreeRow {
  return { slug: "fix", path: ".papote/work/fix", conversation: "c_1", title: "Fix runner", branch: "papote/fix", ahead: 1, changed: 2, gone: false, ...more };
}

// The `worktrees` answer (backend/src/viewed.rs) and its check: the main checkout, then each
// worktree git lists inside the workspace folder, a conversation's named by its record. The branch
// chip lists them so the person picks the folder the chip, Git and Files show.

import { isNum, isRec, isStr } from "./guards.ts";
import { REFUSED_STATES, type RefusedState } from "./types.ts";

/** The main checkout's branch, ahead and behind its upstream. */
export interface MainCheckout {
  branch: string | null;
  detached: boolean;
  head: string | null;
  ahead: number | null;
  behind: number | null;
}

/** Where a worktree started: its source branch (when known) and commit. */
export interface WorktreeBase {
  branch: string | null;
  commit: string;
}

/** One worktree: a conversation's (`slug`, the only kind a view can look at), or another git lists by its folder. */
export interface WorktreeRow {
  slug: string | null;
  path: string;
  conversation: string | null;
  title: string | null;
  branch: string | null;
  /** What it started from: the branch it was made from (null when detached or not recorded) and the full commit. Absent when no record says. */
  base?: WorktreeBase;
  /** Commits ahead of its base; null when git could not say (or it is gone). */
  ahead: number | null;
  /** Changed files, untracked ones included; null when git could not say. */
  changed: number | null;
  gone: boolean;
}

export interface WorktreesOk {
  state: "ok";
  main: MainCheckout;
  worktrees: WorktreeRow[];
  /** All of them; `worktrees` holds at most `worktreesListed`. */
  total: number;
}

export type Worktrees = WorktreesOk | { state: RefusedState; message: string };

const REFUSED: ReadonlySet<string> = new Set(REFUSED_STATES);

const text = (v: unknown): string | null | undefined => (v === null || v === undefined ? null : isStr(v) ? v : undefined);
const count = (v: unknown): number | null | undefined => (v === null || v === undefined ? null : isNum(v) ? v : undefined);

function asMain(v: unknown): MainCheckout | null {
  if (!isRec(v)) return null;
  const [branch, head, ahead, behind] = [text(v.branch), text(v.head), count(v.ahead), count(v.behind)];
  if (branch === undefined || head === undefined || ahead === undefined || behind === undefined) return null;
  return { branch, detached: v.detached === true, head, ahead, behind };
}

function asRow(v: unknown): WorktreeRow | null {
  if (!isRec(v) || !isStr(v.path)) return null;
  const [slug, conversation, title, branch] = [text(v.slug), text(v.conversation), text(v.title), text(v.branch)];
  const [ahead, changed] = [count(v.ahead), count(v.changed)];
  if (slug === undefined || conversation === undefined || title === undefined || branch === undefined || ahead === undefined || changed === undefined) return null;
  const row: WorktreeRow = { slug, path: v.path, conversation, title, branch, ahead, changed, gone: v.gone === true };
  const base = asBase(v.base);
  if (base === undefined) return null;
  if (base !== null) row.base = base;
  return row;
}

/** Absent or null: not known (an older answer); a malformed one makes the row unreadable. */
function asBase(v: unknown): WorktreeBase | null | undefined {
  if (v === null || v === undefined) return null;
  if (!isRec(v) || !isStr(v.commit)) return undefined;
  const branch = text(v.branch);
  return branch === undefined ? undefined : { branch, commit: v.commit };
}

export function asWorktrees(v: unknown): Worktrees | null {
  if (!isRec(v)) return null;
  if (isStr(v.state) && REFUSED.has(v.state)) return isStr(v.message) ? { state: v.state as RefusedState, message: v.message } : null;
  if (v.state !== "ok" || !Array.isArray(v.worktrees)) return null;
  const main = asMain(v.main);
  const rows = v.worktrees.map(asRow);
  if (main === null || !rows.every((r): r is WorktreeRow => r !== null)) return null;
  return { state: "ok", main, worktrees: rows, total: isNum(v.total) ? v.total : rows.length };
}

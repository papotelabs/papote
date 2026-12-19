// The `pulls.summary` answer (backend/src/pulls.rs) and its check: the open pull requests of the
// repository's GitHub remote, each with its checks and unresolved review threads, for the
// Dashboard's Pull requests panel; or why there are none to show.

import { isNum, isRec, isStr } from "./guards.ts";
import { REFUSED_STATES, type RefusedState } from "./types.ts";

/** The checks of a pull request's last commit; `unknown`: the Git token may not read them. */
export type ChecksState = "passing" | "failing" | "pending" | "none" | "unknown";
const CHECKS: ReadonlySet<string> = new Set(["passing", "failing", "pending", "none", "unknown"]);

export interface PullSummary {
  number: number;
  title: string;
  author: string;
  /** Its page on github.com. */
  url: string;
  draft: boolean;
  checks: ChecksState;
  /** Unresolved review threads; null when the token may not read them. */
  unresolved: number | null;
  /** More threads than were read: `unresolved` is a floor. */
  threadsMore: boolean;
}

export interface PullsSummaryOk {
  state: "ok";
  repository: string;
  pulls: PullSummary[];
  /** Every open pull request; `pulls` holds the newest. */
  total: number;
}

/** Why the panel lists none: the backend's states, and the repository's own (`not-repository`…). */
export const PULLS_STATES = ["no-github", "no-token", "credentials", "not-found", "unreachable", "failed"] as const;
export type PullsState = (typeof PULLS_STATES)[number] | RefusedState;

export type PullsSummary = PullsSummaryOk | { state: PullsState; message: string };

const STATES: ReadonlySet<string> = new Set<string>([...PULLS_STATES, ...REFUSED_STATES]);

function asPull(v: unknown): PullSummary | null {
  if (!isRec(v) || !isNum(v.number) || !isStr(v.title) || !isStr(v.author) || !isStr(v.url)) return null;
  if (!isStr(v.checks) || !CHECKS.has(v.checks)) return null;
  const unresolved = v.unresolved === null || v.unresolved === undefined ? null : isNum(v.unresolved) ? v.unresolved : undefined;
  if (unresolved === undefined) return null;
  // Only github.com's pages open: the backend gives no other, and a view never trusts that blindly.
  if (!v.url.startsWith("https://github.com/")) return null;
  return {
    number: v.number, title: v.title, author: v.author, url: v.url, draft: v.draft === true,
    checks: v.checks as ChecksState, unresolved, threadsMore: v.threadsMore === true,
  };
}

export function asPullsSummary(v: unknown): PullsSummary | null {
  if (!isRec(v)) return null;
  if (isStr(v.state) && STATES.has(v.state)) return isStr(v.message) ? { state: v.state as PullsState, message: v.message } : null;
  if (v.state !== "ok" || !isStr(v.repository) || !Array.isArray(v.pulls)) return null;
  const pulls = v.pulls.map(asPull);
  if (!pulls.every((p): p is PullSummary => p !== null)) return null;
  return { state: "ok", repository: v.repository, pulls, total: isNum(v.total) ? v.total : pulls.length };
}

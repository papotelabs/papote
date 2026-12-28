// What the Git plugin's Dashboard panels show of the backend's answers: the Branch panel's lines
// (`changes` and `history`), the Pull requests panel's rows and empty states (`pulls.summary`) and
// the Worktrees panel's rows (`worktrees`). Pure, so it is tested without a shell.

import { workspaceLink, type Outcome, type StatusState } from "@papote/plugin/view";
import type { ChecksState, PullSummary, PullsSummary } from "../../shared/pulls.ts";
import type { ChangesOk, HistoryCommit } from "../../shared/types.ts";
import type { WorktreeRow, WorktreesOk } from "../../shared/worktrees.ts";
import type { PanelWords } from "./strings.ts";

/** The commits the Branch panel lists. */
export const COMMITS_SHOWN = 5;

/** The columns the Dashboard gave the panel (1 to 4), read as untrusted: anything else is 1. */
export function columnsOf(context: Record<string, unknown>): number {
  const c = context.columns;
  return typeof c === "number" && Number.isInteger(c) && c >= 1 && c <= 4 ? c : 1;
}

/** The Git tab, on the main checkout or on the worktree `slug`. */
export function gitLink(slug: string | null = null): string {
  return slug === null ? workspaceLink(["git"]) : workspaceLink(["git"], { wt: slug });
}

/** The Git plugin's settings page, at the Git token. */
export function tokenLink(): string {
  return `${workspaceLink(["settings", "plugins", "plugin", "git"])}#setting-token`;
}

/** The states of an answer that say the read itself failed (git timed out or failed, GitHub was not reached), not what the repository is. */
const FAILED: ReadonlySet<string> = new Set(["timeout", "failed", "unreachable"]);

/**
 * An answer that says the read itself failed, as a read that failed: its sentence is the reason.
 * A panel tells it in a toast and says what is missing (panel.ts), rather than draw it.
 */
export function orFailure<T extends { state: string }>(read: Outcome<T>): Outcome<T> {
  if (!read.ok || !FAILED.has(read.value.state)) return read;
  const message = (read.value as { message?: unknown }).message;
  return { ok: false, reason: typeof message === "string" ? message : read.value.state };
}

/** The icon of the Pull requests panel and its empty states. */
export const PULLS_ICON = "git-pull-request";

/** The icon of the Worktrees panel's rows and empty states: the worktree selector's own. */
export { WORKTREE_ICON } from "../worktreeModel.ts";

/** A line shown alone: its first letter capitalised ("2 unstaged · more files…" stays as is). */
function capitalised(text: string): string {
  const first = text.codePointAt(0);
  if (first === undefined) return text;
  const head = String.fromCodePoint(first);
  return head.toUpperCase() + text.slice(head.length);
}

/**
 * A message git or the backend wrote, shown alone as a sentence: its first letter capitalised and
 * a period at its end when it has no mark there ("the repository has no remote" reads "The
 * repository has no remote."). The backend writes them without one: other views put them inside
 * their own sentence.
 */
export function sentence(message: string): string {
  const text = capitalised(message.trimEnd());
  return text === "" || /[.!?…]$/u.test(text) ? text : `${text}.`;
}

/** A conversation of the workspace. */
export function conversationLink(id: string): string {
  return workspaceLink([], { c: id });
}

// ---- Branch ----

/** The Branch panel's lines, from a `changes` answer. */
export interface BranchLines {
  /** The branch, `Detached at 4e1c2a9`, or `main · no commits yet`. */
  name: string;
  detached: boolean;
  /** `↑2 ↓1 origin/main`, `Up to date with origin/main`, or `Not published`. */
  sync: string;
  /** Whether the branch is off its upstream (ahead or behind): the line's tone. */
  diverged: boolean;
  /** `3 staged · 2 unstaged · 1 untracked`, or `No changes`. */
  changes: string;
  dirty: boolean;
  conflicts: boolean;
  /** `A rebase is in progress`, or null. */
  operation: string | null;
}

export function branchLines(c: ChangesOk, w: PanelWords): BranchLines {
  let name: string;
  if (c.unborn) name = w.t("unborn", { branch: c.branch ?? w.t("noBranch") });
  else if (c.branch === null) name = w.t("detached", { head: c.head ?? "?" });
  else name = c.branch;
  const ahead = c.ahead ?? 0;
  const behind = c.behind ?? 0;
  let sync: string;
  if (c.upstream === null) sync = w.t("noUpstream");
  else if (ahead === 0 && behind === 0) sync = w.t("upToDate", { upstream: c.upstream });
  else {
    const counts = [ahead > 0 ? w.t("ahead", { count: ahead }) : "", behind > 0 ? w.t("behind", { count: behind }) : ""].filter((s) => s !== "").join(" ");
    sync = w.t("aheadBehind", { counts, upstream: c.upstream });
  }
  const parts: string[] = [];
  if (c.conflicts.length > 0) parts.push(w.plural("conflicts", c.conflicts.length));
  if (c.staged.length > 0) parts.push(w.plural("staged", c.staged.length));
  if (c.unstaged.length > 0) parts.push(w.plural("unstaged", c.unstaged.length));
  if (c.untracked.length > 0) parts.push(w.plural("untracked", c.untracked.length));
  // A listing cut at `max`, or git's answer over its cap: the counts are floors.
  if (c.truncated || c.more === true) parts.push(w.t("moreFiles"));
  return {
    name,
    detached: c.branch === null && !c.unborn,
    sync,
    diverged: c.upstream !== null && (ahead > 0 || behind > 0),
    changes: parts.length === 0 ? w.t("clean") : capitalised(parts.join(" · ")),
    dirty: parts.length > 0,
    conflicts: c.conflicts.length > 0,
    operation: c.operation === null ? null : w.t("operation", { operation: c.operation }),
  };
}

/** One commit of the Branch panel. */
export interface CommitLine {
  hash: string;
  short: string;
  subject: string;
  /** When it was committed, for a `ui-time`; null when the date does not read. */
  at: number | null;
}

export function commitLines(commits: readonly HistoryCommit[]): CommitLine[] {
  return commits.slice(0, COMMITS_SHOWN).map((c) => {
    const at = Date.parse(c.date);
    return { hash: c.hash, short: c.short, subject: c.subject, at: Number.isFinite(at) ? at : null };
  });
}

// ---- Pull requests ----

/** The badge of a pull request's checks, on the shared state vocabulary. */
export const CHECKS_STATE: Readonly<Record<ChecksState, StatusState>> = {
  passing: "succeeded",
  failing: "failed",
  pending: "pending",
  none: "idle",
  unknown: "warning",
};

export interface PullLine {
  key: string;
  title: string;
  url: string;
  /** `#12 · bob`. */
  by: string;
  draft: boolean;
  checks: StatusState;
  checksText: string;
  /** `2 unresolved threads`; empty when there are none or the token may not read them. */
  threads: string;
}

export function pullLines(pulls: readonly PullSummary[], w: PanelWords): PullLine[] {
  return pulls.map((p) => {
    let threads = "";
    if (p.unresolved !== null && p.threadsMore) threads = w.t("threadsFloor", { count: p.unresolved });
    else if (p.unresolved !== null && p.unresolved > 0) threads = w.plural("threads", p.unresolved);
    return {
      key: String(p.number),
      title: p.title,
      url: p.url,
      by: w.t("by", { number: p.number, author: p.author }),
      draft: p.draft,
      checks: CHECKS_STATE[p.checks],
      checksText: w.t(`checks.${p.checks}`),
      threads,
    };
  });
}

/** What the Pull requests panel shows instead of a list. */
export interface PullsEmpty {
  title: string;
  text: string;
  icon: string;
  /** Offer the link to the Git token's setting. */
  token: boolean;
}

const EMPTY_ICON: Readonly<Record<string, string>> = {
  "no-github": PULLS_ICON,
  "no-token": "key-round",
  credentials: "key-round",
  "not-found": "circle-help",
};

/**
 * The empty state of an answer that lists nothing; null when it lists pull requests. GitHub not
 * reached or failing never comes here: the panel takes it as a read that failed (`orFailure`),
 * told in a toast.
 */
export function pullsEmpty(answer: PullsSummary, w: PanelWords): PullsEmpty | null {
  if (answer.state === "ok") {
    if (answer.pulls.length > 0) return null;
    return { title: w.t("empty.none"), text: w.t("empty.noneText", { repository: answer.repository }), icon: PULLS_ICON, token: false };
  }
  const known = ["no-github", "no-token", "credentials", "not-found"].includes(answer.state);
  const key = known ? (`empty.${answer.state}` as const) : "empty.failed";
  return {
    title: w.t(key as Parameters<PanelWords["t"]>[0]),
    text: sentence(answer.message),
    icon: EMPTY_ICON[answer.state] ?? "circle-alert",
    token: answer.state === "no-token" || answer.state === "credentials",
  };
}

// ---- Worktrees ----

export interface WorktreeLine {
  key: string;
  /** Its conversation's title, else its folder's name. */
  label: string;
  branch: string | null;
  /** The Git tab on it; null when it is gone. */
  href: string | null;
  conversation: string | null;
  /** `3 uncommitted`, `clean`, `gone` or `changes not read`. */
  state: string;
  tone: "warning" | "success" | "neutral";
}

/** Each conversation's worktree (`slug`): a folder git lists that is none of Papote's is left out. */
export function worktreeLines(answer: WorktreesOk, w: PanelWords): WorktreeLine[] {
  return answer.worktrees
    .filter((r): r is WorktreeRow & { slug: string } => r.slug !== null)
    .map((r) => {
      let state: string;
      let tone: WorktreeLine["tone"] = "neutral";
      if (r.gone) state = w.t("gone");
      else if (r.changed === null) state = w.t("unknownChanges");
      else if (r.changed > 0) {
        state = w.plural("changed", r.changed);
        tone = "warning";
      } else {
        state = w.t("cleanTree");
        tone = "success";
      }
      return {
        key: r.slug,
        label: r.title ?? r.slug,
        branch: r.branch,
        href: r.gone ? null : gitLink(r.slug),
        conversation: r.conversation,
        state,
        tone,
      };
    });
}

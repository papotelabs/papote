// The Git plugin's Dashboard panel Branch (`dashboard.panel` `branch`, `git.branch`): the workspace
// folder's branch (or detached HEAD), ahead and behind its upstream (or "no upstream"), its changed
// files by group, and the last commits, each with its short hash and how long ago. It reads the
// main checkout with the handlers the Git tab uses, `changes` and `history`; the branch and Open Git
// open the Git tab. Read again on `changes` (another folder's, or the panel's own read, are skipped)
// and `branch`, when shown again, and once a minute while shown. Bundled into
// dist/panels/branch.js by `pnpm build`.

import { ask, el, type ElementNode, type Outcome } from "@papote/plugin/view";
import { asChanges, asHistory, type Changes } from "../../shared/types.ts";
import { branchLines, COMMITS_SHOWN, commitLines, gitLink, orFailure, sentence, type CommitLine } from "./model.ts";
import { startPanel, type Frame } from "./panel.ts";
import type { PanelWords } from "./strings.ts";

/** How often the branch is read again while shown, in case the folder changed with no event. */
const READ_MS = 60_000;

interface BranchRead {
  changes: Changes;
  /** The last commits; null when the history could not be read. */
  commits: CommitLine[] | null;
}

async function read(w: PanelWords): Promise<Outcome<BranchRead>> {
  const unreadable = w.t("unreadable");
  const [read, history] = await Promise.all([
    ask("changes", {}, asChanges, unreadable),
    ask("history", { skip: 0, limit: COMMITS_SHOWN }, asHistory, unreadable),
  ]);
  // git timing out or failing is a read that failed, as the call failing is.
  const changes = orFailure(read);
  if (!changes.ok) return changes;
  return { ok: true, value: { changes: changes.value, commits: history.ok ? commitLines(history.value.commits) : null } };
}

function commitList(commits: CommitLine[], w: PanelWords): ElementNode {
  const rows = commits.map((c) =>
    el("ui-list-item", { key: c.hash, label: c.subject }, [
      // A row holds badges, text and times, not code: the hash goes in a badge.
      el("ui-badge", { tone: "neutral" }, [c.short]),
      // The time in small, low text: bare, it is drawn at the body size, larger than the subject.
      ...(c.at === null ? [] : [el("ui-text", { size: "small", emphasis: "low" }, [el("ui-time", { at: c.at, precision: "minute" })])]),
    ]));
  return el("ui-item-list", { label: w.t("commitsLabel"), density: "compact", empty: w.t("noCommits") }, rows);
}

function body(value: BranchRead, { w }: Frame): ElementNode {
  const c = value.changes;
  // The backend's sentence may be long (it names a folder): the text under a short title, never the title.
  if (c.state !== "ok") {
    return el("ui-empty", { title: w.t("unread.branch"), text: sentence(c.message), icon: "git-branch" }, [el("ui-link", { href: gitLink() }, [w.t("openGit")])]);
  }
  const lines = branchLines(c, w);
  // The branch's name opens the Git tab; a detached HEAD reads in amber.
  const head = el("ui-row", { gap: 2, justify: "between", wrap: true }, [
    el("ui-text", { truncate: true, ...(lines.detached ? { tone: "warning" } : {}) }, [el("ui-link", { href: gitLink() }, [lines.name])]),
    el("ui-link", { href: gitLink() }, [w.t("openGit")]),
  ]);
  const parts: ElementNode[] = [
    head,
    el("ui-text", { size: "small", ...(lines.diverged ? { tone: "warning" } : { emphasis: "low" }) }, [lines.sync]),
    el("ui-text", { size: "small", ...(lines.conflicts ? { tone: "danger" } : lines.dirty ? { tone: "warning" } : { emphasis: "low" }) }, [lines.changes]),
  ];
  if (lines.operation !== null) parts.push(el("ui-text", { size: "small", tone: "warning" }, [lines.operation]));
  if (value.commits !== null) parts.push(commitList(value.commits, w));
  return el("ui-stack", { gap: 2 }, parts);
}

/** A `changes` notice for this panel: the main checkout's, with a fingerprint other than the one shown. */
function wanted(name: string, data: unknown, last: BranchRead | null): boolean {
  if (name !== "changes" || typeof data !== "object" || data === null) return true;
  const notice = data as { folder?: unknown; fingerprint?: unknown };
  if (typeof notice.folder === "string") return false;
  return !(last !== null && last.changes.state === "ok" && notice.fingerprint === last.changes.fingerprint);
}

startPanel<BranchRead>({ id: "branch", missing: "missing.branch", read, everyMs: READ_MS, events: ["changes", "branch"], wanted, loading: "reading", body });

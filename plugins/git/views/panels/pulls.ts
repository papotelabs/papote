// The Git plugin's Dashboard panel Pull requests (`dashboard.panel` `pulls`, `git.pulls`): the
// open pull requests of the repository's GitHub remote (origin on github.com over https), each with
// its title, number, author, checks and unresolved review threads; its title is a link to its page
// on github.com, which the shell opens in the system's browser. The backend's `pulls.summary`
// asks GitHub with the Git token; with no GitHub remote, no token, none open, or GitHub refusing the
// token, the panel says so (with a link to the token's setting where it helps); GitHub silent or
// failing is a read that failed: a toast, and Pull requests not loaded with Retry. Read again when
// shown, after a push, a fetch or a pull request opened (`branch`), and every 5 minutes while
// shown: checks change on GitHub, which tells Papote nothing. Bundled into dist/panels/pulls.js.

import { ask, el, type ElementNode, type Outcome } from "@papote/plugin/view";
import { asPullsSummary, type PullsSummary } from "../../shared/pulls.ts";
import { gitLink, orFailure, pullLines, pullsEmpty, sentence, tokenLink, type PullLine } from "./model.ts";
import { startPanel, type Frame } from "./panel.ts";
import type { PanelWords } from "./strings.ts";

/** How often GitHub is asked again while the panel is shown. */
const READ_MS = 5 * 60_000;
/** The writes after which GitHub may say something new: its branches or pull requests moved. */
const REMOTE_WRITES: ReadonlySet<string> = new Set(["push", "fetch", "pull", "create_pull_request", "worktree.end"]);

async function read(w: PanelWords): Promise<Outcome<PullsSummary>> {
  return orFailure(await ask("pulls.summary", {}, asPullsSummary, w.t("unreadable")));
}

function row(p: PullLine, w: PanelWords, narrow: boolean): ElementNode {
  const parts: ElementNode[] = [
    el("ui-link", { href: p.url }, [p.title]),
    el("ui-status", { state: p.checks }, [p.checksText]),
  ];
  if (p.draft) parts.push(el("ui-badge", { tone: "neutral" }, [w.t("draft")]));
  if (p.threads !== "") parts.push(el("ui-badge", { icon: "message-square", tone: "warning" }, [p.threads]));
  return el("ui-list-item", { key: p.key, ...(narrow ? {} : { detail: p.by }) }, narrow ? [...parts, el("ui-text", { size: "small", emphasis: "low" }, [p.by])] : parts);
}

function body(value: PullsSummary, frame: Frame): ElementNode {
  const { w } = frame;
  const empty = pullsEmpty(value, w);
  if (empty !== null) {
    const actions: ElementNode[] = [];
    if (empty.token) actions.push(el("ui-link", { href: tokenLink() }, [w.t("setToken")]));
    return el("ui-empty", { title: empty.title, text: empty.text, icon: empty.icon }, actions);
  }
  // Never reached (`pullsEmpty` has a state for every answer but a list): it tells the compiler so, in the same shape.
  if (value.state !== "ok") return el("ui-empty", { title: w.t("empty.failed"), text: sentence(value.message), icon: "circle-alert" });
  const narrow = frame.columns <= 1;
  const list = el("ui-item-list", { label: w.t("pullsLabel", { repository: value.repository }) }, pullLines(value.pulls, w).map((p) => row(p, w, narrow)));
  const foot: ElementNode[] = [];
  if (value.total > value.pulls.length) foot.push(el("ui-text", { size: "small", emphasis: "low" }, [w.t("pullsMore", { shown: value.pulls.length, total: value.total })]));
  foot.push(el("ui-link", { href: gitLink() }, [w.t("openGit")]));
  // Open Git at the end, alone or after the count.
  return el("ui-stack", { gap: 2 }, [list, el("ui-row", { gap: 2, justify: foot.length > 1 ? "between" : "end", wrap: true }, foot)]);
}

/** A `branch` notice of a write that reached the remote; one that names none is read as one. */
function wanted(_name: string, data: unknown): boolean {
  const method = typeof data === "object" && data !== null ? (data as { method?: unknown }).method : undefined;
  return typeof method !== "string" || REMOTE_WRITES.has(method);
}

startPanel<PullsSummary>({ id: "pulls", missing: "missing.pulls", read, everyMs: READ_MS, events: ["branch"], wanted, loading: "readingGithub", body });

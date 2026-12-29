// The Git plugin's Dashboard panel Worktrees (`dashboard.panel` `worktrees`, `git.worktrees`): each
// conversation's worktree of the repository (`.papote/work/<slug>`), as the branch switcher lists
// them with the `worktrees` handler: the conversation that owns it (its title, a link to it, at
// every width: the row's parts wrap) when the plugin's record knows it, its branch, and whether it
// has uncommitted changes. Its name opens the Git tab on that worktree (`wt`), and so does Enter
// or a double-click on its row (`activate`, a `navigate` to the same route); a gone one opens
// nothing. Read again when shown, on `changes` and `branch` (a worktree made, ended, or changed),
// and every 5 minutes while shown: each row costs a `git status` of its folder. Bundled into
// dist/panels/worktrees.js.

import { ask, el, navigate, type ElementNode, type Outcome } from "@papote/plugin/view";
import { asWorktrees, type Worktrees } from "../../shared/worktrees.ts";
import { conversationLink, gitLink, orFailure, sentence, WORKTREE_ICON, worktreeLines, type WorktreeLine } from "./model.ts";
import { startPanel, type Frame } from "./panel.ts";
import type { PanelWords } from "./strings.ts";

/** How often the worktrees are read again while shown. */
const READ_MS = 5 * 60_000;

async function read(w: PanelWords): Promise<Outcome<Worktrees>> {
  return orFailure(await ask("worktrees", {}, asWorktrees, w.t("unreadable")));
}

function row(r: WorktreeLine, w: PanelWords): ElementNode {
  const name = r.href === null ? el("ui-text", { emphasis: "low" }, [r.label]) : el("ui-link", { href: r.href }, [r.label]);
  const parts: ElementNode[] = [name, el("ui-badge", { tone: r.tone, mark: true }, [r.state])];
  if (r.conversation !== null) parts.push(el("ui-link", { href: conversationLink(r.conversation) }, [w.t("openConversation")]));
  return el("ui-list-item", { key: r.key, icon: WORKTREE_ICON, dim: r.href === null, ...(r.branch === null ? {} : { detail: r.branch }) }, parts);
}

function body(value: Worktrees, { w }: Frame): ElementNode {
  // The backend's sentence under a short title, never as the title.
  if (value.state !== "ok") return el("ui-empty", { title: w.t("unread.worktrees"), text: sentence(value.message), icon: WORKTREE_ICON });
  const lines = worktreeLines(value, w);
  if (lines.length === 0) return el("ui-empty", { title: w.t("noWorktrees"), text: w.t("noWorktreesText"), icon: WORKTREE_ICON });
  const foot: ElementNode[] = [];
  if (value.total > value.worktrees.length) foot.push(el("ui-text", { size: "small", emphasis: "low" }, [w.t("worktreesMore", { shown: value.worktrees.length, total: value.total })]));
  foot.push(el("ui-link", { href: gitLink() }, [w.t("openGit")]));
  /** Enter or a double-click on a row opens what its name's link opens; a gone worktree's, nothing. */
  const activate = ({ key }: { key: string }): void => {
    const href = lines.find((r) => r.key === key)?.href ?? null;
    if (href !== null) navigate(href);
  };
  return el("ui-stack", { gap: 2 }, [
    el("ui-item-list", { label: w.t("worktreesLabel") }, lines.map((r) => row(r, w)), { activate }),
    // Open Git at the end, alone or after the count.
    el("ui-row", { gap: 2, justify: foot.length > 1 ? "between" : "end", wrap: true }, foot),
  ]);
}

/** A `changes` notice of a worktree (its `folder`): the main checkout's own change no row shows. */
function wanted(name: string, data: unknown): boolean {
  if (name !== "changes") return true;
  return typeof data === "object" && data !== null && typeof (data as { folder?: unknown }).folder === "string";
}

startPanel<Worktrees>({ id: "worktrees", missing: "missing.worktrees", read, everyMs: READ_MS, events: ["changes", "branch"], wanted, loading: "reading", body });

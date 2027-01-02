// Pieces the Changes pane and the Git tab both draw: the branch line, a status letter, and the
// notice of a repository Git cannot read (wiki: Git plugin › Edge states); and how both read again
// on Git's notices.

import { el, onViewEvent, workspaceLink, type ElementNode, type PageHeaderProps, type Tone, type ToolbarItem } from "@papote/plugin/view";
import type { ChangesOk } from "../shared/types.ts";
import type { WorktreeRow } from "../shared/worktrees.ts";
import { WORKTREE_ICON } from "./worktreeModel.ts";
import { sameFolder } from "./folder.ts";
import type { Words } from "./strings.ts";

/** A page of the Git tab: its one header, and the body drawn under it. */
export interface Page {
  head: ElementNode<"ui-page-header">;
  body: ElementNode[];
  /**
   * The body pads itself and its nodes stand straight in the page's root, after the header: they
   * reach the page's edges (the Review screen's line, diff and bar), and a `ui-scroll` among them
   * makes the page fill. `placed` is told that root and the index just past the body's last node.
   */
  flush?: boolean;
  placed?: (parent: ElementNode, end: number) => void;
}

/** A header's toolbar: the view's controls, its actions, and what a press of one does. */
export interface HeadBar {
  label: string;
  overflowLabel: string;
  items: ToolbarItem[];
  controls?: ElementNode[];
  press: (key: string) => void;
}

/** The one header of a page: its title props, its facts (`ui-page-meta`) and its toolbar. */
export function pageHead(props: PageHeaderProps, facts: ElementNode[] = [], bar?: HeadBar): ElementNode<"ui-page-header"> {
  const children: ElementNode[] = [];
  if (facts.length > 0) children.push(el("ui-page-meta", {}, facts));
  if (bar && (bar.items.length > 0 || (bar.controls ?? []).length > 0)) {
    children.push(el("ui-page-toolbar", { label: bar.label, overflowLabel: bar.overflowLabel, items: bar.items }, bar.controls ?? [], { press: ({ key }) => bar.press(key) }));
  }
  return el("ui-page-header", props, children);
}

/** The branch, or "detached at …", or "no commits yet", then ahead and behind: a header's facts. */
export function branchFacts(w: Words, changes: ChangesOk): ElementNode[] {
  const name = changes.branch ?? w.t("noBranch");
  let label = w.t("branch", { branch: name });
  if (changes.unborn) label = w.t("unborn", { branch: name });
  else if (changes.detached) label = w.t("detached", { head: changes.head ?? "" });
  const parts: ElementNode[] = [el("ui-chip", { tone: changes.detached ? "warning" : "neutral" }, [label])];
  if (changes.ahead) parts.push(el("ui-text", { size: "small", emphasis: "low" }, [w.t("ahead", { count: changes.ahead })]));
  if (changes.behind) parts.push(el("ui-text", { size: "small", emphasis: "low" }, [w.t("behind", { count: changes.behind })]));
  return parts;
}

/** The branch line, as the Changes pane draws it. */
export function branchLine(w: Words, changes: ChangesOk): ElementNode {
  return el("ui-row", { gap: 1, align: "center", wrap: true }, branchFacts(w, changes));
}

/**
 * A status letter as the person reads it, as Files marks the same file: `U` untracked (git's `?`),
 * `!` a conflict (git's two letters, `UU`); the others as git writes them. Display only: the
 * answers and the agent's tools keep git's letters.
 */
export function shownLetter(letter: string): string {
  if (letter.length > 1) return "!";
  return letter === "?" ? "U" : letter;
}

/** A status letter as a badge: `M`, `A`, `U`, `!`… */
export function letterBadge(letter: string, tone: Tone): ElementNode {
  return el("ui-badge", { tone }, [shownLetter(letter)]);
}

/** What a status letter means, in words (`Modified`), shown beside its badge. */
export function letterMeaning(w: Words, letter: string): string {
  const first = letter.length > 1 ? "U" : letter;
  return w.maybe(`letter.${first}`, letter);
}

/**
 * The notice of a folder Git has nothing to show for (not a repository, outside the workspace, git
 * missing): what, what to do, and git's own sentence. A read git failed (`timeout`, `failed`) is not
 * drawn here: it is a toast, and its place says what is missing (failures.ts).
 */
export function stateNotice(w: Words, changes: { state: string; message: string }): ElementNode[] {
  const hint = w.maybe(`hint.${changes.state}`, "");
  const nodes: ElementNode[] = [el("ui-text", { emphasis: "high" }, [w.maybe(`state.${changes.state}`, changes.state)])];
  if (hint !== "") nodes.push(el("ui-text", { size: "small" }, [hint]));
  nodes.push(el("ui-text", { size: "small", emphasis: "low" }, [changes.message]));
  return nodes;
}

/**
 * The banner above the Git tab while a worktree is looked at (mockup git-worktrees page 3): whose
 * worktree it is, linked to its conversation, its folder and branch, and Back to the main checkout.
 */
export function worktreeBanner(w: Words, slug: string, row: WorktreeRow | null, back: () => void): ElementNode {
  const folder = row?.path ?? `.papote/work/${slug}`;
  const words: (ElementNode | string)[] = [];
  if (row?.conversation) {
    const name = row.title ?? slug;
    words.push(w.t("wt.bannerBefore"), el("ui-link", { href: workspaceLink([], { c: row.conversation }), tone: "primary" }, [name]), ": ", el("ui-code", {}, [folder]));
  } else {
    words.push(w.t("wt.bannerFolder"), el("ui-code", {}, [folder]));
  }
  if (row?.branch) words.push(w.t("wt.on"), el("ui-code", {}, [row.branch]));
  words.push(w.t("wt.bannerAfter"));
  return el("ui-panel", { label: w.t("wt.viewing"), tone: "primary" }, [
    el("ui-row", { gap: 3, justify: "between", wrap: true }, [
      el("ui-row", { gap: 2 }, [el("ui-badge", { icon: WORKTREE_ICON, tone: "primary" }), el("ui-text", {}, words)]),
      el("ui-button", { size: "small", icon: "arrow-left" }, [w.t("wt.back")], { press: back }),
    ]),
  ]);
}

/** A view that reads the repository's changes: the reads still out, and what it last read. */
export interface ChangesReader {
  readonly reading: number;
  readonly fingerprint: string | null;
  /** `asked`: false for a read a notice started, whose failure is not told when something is already shown. */
  load(asked?: boolean): Promise<void>;
}

/** How often a notice that came during a read looks whether that read ended. */
export const NOTICE_WAIT_MS = 100;

/**
 * Reads again on Git's notices: `changes` of the folder it looks at with a fingerprint the view has
 * not seen (another of Git's views read something new), and `branch` (a branch switched, created,
 * fetched or ended with its worktree: the files and the History may differ now). A notice that comes
 * while a read is out is looked at again once that read ends: the read may have started before the
 * change it tells (an End and merge), and a fingerprint it brings back that the read got is dropped then.
 */
export function readOnNotices(reader: () => ChangesReader | null): void {
  const follow = (wanted: (view: ChangesReader) => boolean): void => {
    const view = reader();
    if (view === null) return;
    if (view.reading > 0) setTimeout(() => follow(wanted), NOTICE_WAIT_MS);
    else if (wanted(view)) void view.load(false);
  };
  onViewEvent("changes", (data) => {
    // Another folder's changes (a worktree's, while this view looks at the main checkout).
    if (!sameFolder(data)) return;
    const fingerprint = typeof data === "object" && data !== null ? (data as Record<string, unknown>).fingerprint : null;
    follow((view) => fingerprint !== view.fingerprint);
  });
  onViewEvent("branch", () => follow(() => true));
}

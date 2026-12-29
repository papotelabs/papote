// The Review screen's header (reviewDiff.ts draws the rest): the pair it compares, as a chip that
// brings the Review pane to the front; or, when the review is one commit (the History opens one),
// the commit itself: "Commit 26d5e03", its subject, author and date, what it is compared with when
// that is not plain (a merge, the first commit), and History to go back to the list.

import { el, navigate, type ElementNode, type Outcome, type ToolbarItem } from "@papote/plugin/view";
import type { Review, ReviewCommit } from "../shared/review.ts";
import { when } from "./explore.ts";
import { overviewHref } from "./model.ts";
import { pageHead, type HeadBar } from "./parts.ts";
import { reviewHref, shortRef, type ReviewTarget } from "./reviewModel.ts";
import { pairLine } from "./reviewPair.ts";
import type { Words } from "./strings.ts";

/** What the header needs from the screen: the file shown, whether the History opened a commit, and a read of the review again. */
export interface TitleHooks {
  current: string | null;
  /** The address says the History opened one commit: before its facts are read, the header is "Commit <short>" all the same. */
  fromHistory?: boolean;
  reload(): void;
}

/** The short hash of the commit the History opened, before the review says more; null when the review is not one. */
function openedCommit(target: ReviewTarget, hooks: TitleHooks): string | null {
  return hooks.fromHistory === true && target.source.kind === "branches" ? shortRef(target.source.head) : null;
}

/** The commit the review shows, when the backend read one and the address names it: a review's, or one whose changes cannot be shown (`shallow`). */
export function shownCommit(read: Outcome<Review> | null, target: ReviewTarget): ReviewCommit | null {
  const commit = read?.ok === true ? read.value.commit : undefined;
  return commit !== undefined && target.source.kind === "branches" && target.source.head === commit.hash ? commit : null;
}

/** Author and date, then what the commit is compared with when it is not its one parent. */
function commitFacts(w: Words, commit: ReviewCommit): ElementNode[] {
  const facts: ElementNode[] = [el("ui-text", { emphasis: "low" }, [w.t("rv.commit.by", { author: commit.author, date: when(w, commit.date) })])];
  if (commit.parents.length > 1) facts.push(el("ui-text", { tone: "warning" }, [w.t("rv.commit.merge")]));
  if (commit.parents.length === 0) facts.push(el("ui-text", { emphasis: "low" }, [w.t("rv.commit.first")]));
  return facts;
}

/** Past this many lines, or this many characters, the body is folded behind "Message" so the files stay in sight. */
const BODY_LINES = 2;
const BODY_CHARS = 160;

/** Whether the body is unfolded: kept while the same commit is shown, folded again when another is. */
export class MessageFold {
  private shown: string | null = null;
  private open = false;

  isOpen(hash: string): boolean {
    if (hash !== this.shown) {
      this.shown = hash;
      this.open = false;
    }
    return this.open;
  }

  set(hash: string, open: boolean): void {
    if (hash === this.shown) this.open = open;
  }
}

/** The body's paragraphs (split on blank lines), each a list of its lines, as written: never read as Markdown. */
export function bodyParagraphs(body: string): string[][] {
  const out: string[][] = [];
  let paragraph: string[] | null = null;
  for (const line of body.split(/\r?\n/)) {
    if (line.trim() === "") {
      paragraph = null;
      continue;
    }
    if (paragraph === null) {
      paragraph = [];
      out.push(paragraph);
    }
    paragraph.push(line.trimEnd());
  }
  return out;
}

/** Whether the body is long enough to fold: more than two lines, or more than about 160 characters. */
export function bodyFolds(body: string): boolean {
  const text = body.trim();
  return text.split(/\r?\n/).length > BODY_LINES || text.length > BODY_CHARS;
}

/** The commit's message after its subject, drawn above the files, one text per line and a gap between paragraphs; a long one is folded; nothing when there is none. */
export function commitBody(w: Words, commit: ReviewCommit | null, fold: MessageFold): ElementNode[] {
  if (commit === null) return [];
  const hash = commit.hash;
  // Asked of every commit shown, a short or empty body included: a long one shown again starts folded.
  const open = fold.isOpen(hash);
  if (commit.body.trim() === "") return [];
  const lines = (p: string[]): ElementNode => el("ui-stack", { gap: 0 }, p.map((line) => el("ui-text", { size: "small" }, [line])));
  const text = el("ui-stack", { gap: 2 }, bodyParagraphs(commit.body).map(lines));
  if (!bodyFolds(commit.body)) return [text];
  return [el("ui-disclosure", { label: w.t("rv.commit.message"), open }, [text], { toggle: ({ open: now }) => fold.set(hash, now) })];
}

/** The header: the commit when the review is one, else "Review" with the pair; Refresh, and History for a commit. */
export function reviewHead(w: Words, target: ReviewTarget, read: Outcome<Review> | null, hooks: TitleHooks): ElementNode<"ui-page-header"> {
  const commit = shownCommit(read, target);
  const opened = commit === null ? openedCommit(target, hooks) : commit.short;
  const items: ToolbarItem[] = opened === null ? [] : [{ key: "history", label: w.t("rv.commit.history"), icon: "arrow-left" }];
  items.push({ key: "refresh", label: w.t("refreshLabel"), icon: "refresh-cw", iconOnly: true });
  const bar: HeadBar = {
    label: w.t("actionsLabel"),
    overflowLabel: w.t("moreActions"),
    items,
    press: (key) => {
      if (key === "history") navigate(overviewHref());
      else hooks.reload();
    },
  };
  if (commit !== null) return pageHead({ title: w.t("rv.commit.title", { short: commit.short }), meta: commit.subject }, commitFacts(w, commit), bar);
  if (opened !== null) return pageHead({ title: w.t("rv.commit.title", { short: opened }) }, [], bar);
  // The pair in a line ("dev ← chat/refactor-queue"); pressing it brings the Review pane, where the pair is changed, to the front.
  const pair = el("ui-chip", { label: pairLine(w, target.source, read), size: "small", mono: true }, [], { press: () => navigate(reviewHref(target, hooks.current ?? "")) });
  return pageHead({ title: w.t("rv.diff.title") }, [pair], bar);
}

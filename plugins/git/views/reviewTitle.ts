// What the Review pane says of the review open (reviewRail.ts draws the rest): its title (the pull
// request's, the conversation's) over the pair it compares, `base ← compare`; or, when the review is
// one commit (the History opens one), the commit itself: "Commit 26d5e03", its subject, author and
// date, what it is compared with when that is not plain (a merge, the first commit), and the rest of
// its message, folded when long.

import { el, type ElementNode, type Outcome } from "@papote/plugin/view";
import type { Review, ReviewCommit } from "../shared/review.ts";
import { when } from "./explore.ts";
import { shortRef, type ReviewTarget } from "./reviewModel.ts";
import { pairLine } from "./reviewPair.ts";
import type { Words } from "./strings.ts";

/** The short hash of the commit the History opened (`fromHistory`), before the review says more; null when the review is not one. */
function openedCommit(target: ReviewTarget, fromHistory: boolean): string | null {
  return fromHistory && target.source.kind === "branches" ? shortRef(target.source.head) : null;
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

/** Where the hash of the commit unfolded is held: "" for none. */
export interface FoldStore {
  get(): string;
  set(hash: string): void;
  clear(): void;
}

/**
 * Whether the body is unfolded: kept while the same commit is shown, folded again when another is.
 * `store` holds the commit unfolded (the pane's is kept, kept.ts `review.message`, so it comes back
 * unfolded after a tab switch or a restart); by default, memory.
 */
export class MessageFold {
  private shown: string | null = null;
  private readonly store: FoldStore;

  constructor(store?: FoldStore) {
    let open = "";
    this.store = store ?? { get: () => open, set: (hash) => { open = hash; }, clear: () => { open = ""; } };
  }

  isOpen(hash: string): boolean {
    if (hash !== this.shown) {
      this.shown = hash;
      if (this.store.get() !== hash && this.store.get() !== "") this.store.clear();
    }
    return this.store.get() === hash;
  }

  set(hash: string, open: boolean): void {
    if (hash !== this.shown) return;
    if (open) this.store.set(hash);
    else this.store.clear();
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

/** The commit's message after its subject, drawn above the list of files, one text per line and a gap between paragraphs; a long one is folded; nothing when there is none. */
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

/**
 * The pane's lines on the review open: the commit when it is one (its title, subject and facts),
 * else its title (`title`: the conversation's; a pull request's is read from the review) over the
 * pair, or the pair alone.
 */
export function sourceLines(w: Words, target: ReviewTarget, read: Outcome<Review> | null, o: { fromHistory: boolean; title: string | null; fold: MessageFold }): ElementNode[] {
  const commit = shownCommit(read, target);
  const opened = commit === null ? openedCommit(target, o.fromHistory) : commit.short;
  const heading = (text: string): ElementNode => el("ui-text", { emphasis: "high" }, [text]);
  if (commit !== null) return [heading(w.t("rv.commit.title", { short: commit.short })), el("ui-text", { size: "small" }, [commit.subject]), ...commitFacts(w, commit), ...commitBody(w, commit, o.fold)];
  if (opened !== null) return [heading(w.t("rv.commit.title", { short: opened }))];
  const { source } = target;
  const pull = read?.ok === true && read.value.state === "ok" ? read.value.pull : undefined;
  const title = pull === undefined ? o.title : w.t("rv.pulls.row", { number: pull.number, title: pull.title });
  // A base the person chose for a pull request is the one compared with, not the pull request's own.
  const ownBase = source.kind === "pr" && source.base === undefined;
  const line = pull !== undefined && ownBase ? w.t("rv.cmp.pair", { base: pull.base, compare: pull.head }) : pairLine(w, source, read);
  const pair = el("ui-text", { size: "small", emphasis: title === null ? "high" : "low" }, [line]);
  return title === null ? [pair] : [heading(title), pair];
}

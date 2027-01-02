// What the Review pane (reviewPane.ts) draws besides its chooser and its rail: the two-sided
// picker (its box with its label, Refresh and the picker, or the pickers' place while no branch is
// listed; the pull requests' status; the review picked, its counts and Open the review, or why there
// is none), the back buttons, the note of a list not refreshed. Pure builders: the pane owns the state.

import { el, type ElementNode, type Outcome } from "@papote/plugin/view";
import type { Branches, BranchesOk } from "../shared/branches.ts";
import type { PullsOk, Review, ReviewOk, ReviewRefused } from "../shared/review.ts";
import { failureOf, notLoaded } from "./failures.ts";
import { stateNotice } from "./parts.ts";
import { listNotes } from "./reviewHeader.ts";
import { progress, shortRef, type ReviewTarget } from "./reviewModel.ts";
import { conversationOf, type Lists, type Pair, type Side } from "./reviewPair.ts";
import { comparePicker } from "./reviewPicker.ts";
import type { PaneSources } from "./reviewSources.ts";
import { sourceLines, type MessageFold } from "./reviewTitle.ts";
import type { Key, Words } from "./strings.ts";

/** A small back button: Back to the review, Back to the list. */
export function backButton(w: Words, key: Key, press: () => void): ElementNode {
  return el("ui-row", {}, [el("ui-button", { size: "small", emphasis: "low", icon: "arrow-left" }, [w.t(key)], { press })]);
}

/** The last read failed: what is drawn is from the read before, said so, with Retry. */
export function staleNote(w: Words, retry: () => void): ElementNode {
  const button = el("ui-button", { size: "small", emphasis: "low", icon: "refresh-cw" }, [w.t("retry")], { press: retry });
  return el("ui-row", { gap: 1, align: "center", wrap: true }, [el("ui-text", { size: "small", emphasis: "low" }, [w.t("rv.stale")]), button]);
}

/** Include uncommitted changes, under a conversation's review, with how many files are uncommitted. */
export function uncommittedRow(w: Words, on: boolean, changed: number, change: (on: boolean) => void): ElementNode {
  const switcher = el("ui-switch", { label: w.t("rv.cmp.uncommitted"), checked: on }, [], { change: ({ checked }) => change(checked) });
  return el("ui-row", { gap: 2, align: "center", wrap: true }, [switcher, ...(changed > 0 ? [el("ui-text", { size: "small", emphasis: "low" }, [w.plural("rv.uncommittedFiles", changed)])] : [])]);
}

/** What the picker's box shows. */
export interface PickerBox {
  branches: BranchesOk | null;
  branchesRead: Outcome<Branches> | null;
  pair: Pair;
  lists: Lists;
  guessed: boolean;
}

/** The two-sided picker under its label and Refresh; while no branch is listed, what the pane says in its place. */
export function pickerBox(w: Words, box: PickerBox, hooks: { refresh(): void; pick(side: Side, value: string): void; setUncommitted(on: boolean): void }): ElementNode {
  const refresh = el("ui-icon-button", { icon: "refresh-cw", label: w.t("rv.refresh"), size: "small" }, [], { press: () => hooks.refresh() });
  const picker = box.branches === null ? unlistedNode(w, box.branchesRead, () => hooks.refresh()) : comparePicker(w, { pair: box.pair, lists: box.lists, guessed: box.guessed }, hooks);
  return el("ui-stack", { gap: 1 }, [el("ui-row", { gap: 1, align: "center", justify: "between" }, [el("ui-text", { emphasis: "high", size: "small" }, [w.t("rv.cmp.label")]), refresh]), picker]);
}

/** Why the compare picker's Pull requests group has no pull request, in a word or two; null while they load or are listed. */
export function pullsNote(w: Words, pulls: Outcome<PullsOk | ReviewRefused> | "loading" | null): string | null {
  if (pulls === null || pulls === "loading") return null;
  if (!pulls.ok || failureOf(w, pulls) !== null) return w.t("rv.pulls.note.failed");
  const answer = pulls.value;
  if (answer.state === "ok") return null;
  return w.maybe(`rv.pulls.note.${answer.reason ?? ""}`, answer.message);
}

/**
 * Why the chooser lists no pull request, as a sentence with what to do: the backend's words are a
 * fragment for a toast's cause ("this repository has no remote to list pull requests of").
 */
export function pullsRefusal(w: Words, answer: ReviewRefused): string {
  // A reason with no words of ours: the backend's sentence as it is, a fragment put in one.
  const said = /^\p{Lu}/u.test(answer.message) ? answer.message : w.t("rv.ch.pulls.other", { reason: answer.message.replace(/\.$/, "") });
  return w.maybe(`rv.ch.pulls.${answer.reason ?? ""}`, said);
}

/**
 * The pickers' place while no branch is listed: a spinner until the branches answer; then, when
 * the read failed, that they are not loaded, with Retry; when the folder is one Git cannot read
 * here (a linked worktree of a repository outside the workspace, not a repository…), what it is,
 * as the tab says it, Refresh beside the label reading it again.
 */
export function unlistedNode(w: Words, read: Outcome<Branches> | null, retry: () => void): ElementNode {
  if (read === null) return el("ui-spinner", { label: w.t("rv.branches.loading") });
  if (!read.ok || failureOf(w, read) !== null || read.value.state === "ok") return notLoaded(w, "missing.branches", retry);
  return el("ui-stack", { gap: 1 }, stateNotice(w, read.value));
}

/**
 * Under the pickers, when the current source is a pull request (`current`) that cannot be read: why,
 * with Retry; when the list is cut, that. Nothing while they load or are all listed: the picker's
 * group says why it is empty.
 */
export function pullStatusNodes(w: Words, pulls: Outcome<PullsOk | ReviewRefused> | "loading" | null, current: boolean, retry: () => void): ElementNode[] {
  if (pulls === null || pulls === "loading") return [];
  if (!pulls.ok || failureOf(w, pulls) !== null) return current ? [notLoaded(w, "missing.pulls", retry)] : [];
  const answer = pulls.value;
  if (answer.state !== "ok") return !current ? [] : [el("ui-text", { tone: "warning", size: "small" }, [w.maybe(`rv.refused.${answer.reason ?? ""}`, answer.message)])];
  return answer.more ? [el("ui-text", { emphasis: "low", size: "small" }, [w.t("rv.pulls.more")])] : [];
}

/** What the head of the review's list shows of it. */
export interface HeadOf {
  target: ReviewTarget | null;
  review: Outcome<Review> | "loading" | null;
  pair: Pair;
  sources: PaneSources;
  fromHistory: boolean;
  fold: MessageFold;
  /** The conversation's base was not recorded: the base shown is a guess. */
  guessed: boolean;
}

/** The source's lines in the list's head, Include uncommitted changes when a conversation filled the pair, and that the base is a guess. */
export function headNodes(w: Words, head: HeadOf, setUncommitted: (on: boolean) => void): ElementNode[] {
  const target = head.target;
  if (target === null) return [];
  const conversation = conversationOf(head.pair, head.sources.lists());
  const out = sourceLines(w, target, head.review === "loading" ? null : head.review, { fromHistory: head.fromHistory, title: conversation?.title ?? null, fold: head.fold });
  if (conversation !== null) {
    const c = head.pair.compare;
    const changed = c?.kind === "branch" ? (head.sources.trees?.worktrees.find((r) => r.slug === c.folder)?.changed ?? 0) : 0;
    out.push(uncommittedRow(w, conversation.uncommitted, changed, setUncommitted));
  }
  if (head.guessed) out.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("rv.cmp.guessed", { base: shortRef(head.pair.base) })]));
  return out;
}

/** What the pane's two-sided picker shows, and what it does. */
export interface PickerView {
  sources: PaneSources;
  pair: Pair;
  guessed: boolean;
  review: Outcome<Review> | "loading" | null;
  /** Back to the review, when Review something else was pressed over one. */
  above: ElementNode[];
}

export interface PickerHooks {
  back(): void;
  refresh(): void;
  pick(side: Side, value: string): void;
  setUncommitted(on: boolean): void;
  retry(): void;
  open(): void;
}

/** The pane's two-sided picker: Back to the list, the box, the pull requests' status, the review picked. */
export function pickerView(w: Words, view: PickerView, hooks: PickerHooks): ElementNode<"ui-stack"> {
  const src = view.sources;
  const pulls = pullStatusNodes(w, src.pulls, view.pair.compare?.kind === "pr", () => void src.loadPulls(true));
  const result = resultNodes(w, view.review, hooks);
  const box = pickerBox(w, { branches: src.branches, branchesRead: src.branchesRead, pair: view.pair, lists: src.lists(), guessed: view.guessed }, hooks);
  return el("ui-stack", { gap: 2, pad: 2 }, [backButton(w, "rv.ch.backToList", hooks.back), ...view.above, box, ...pulls, ...result]);
}

/** Under the source: the counts and Open the review (`open`), or why there is none (Retry: `retry`). */
export function resultNodes(w: Words, review: Outcome<Review> | "loading" | null, hooks: { retry: () => void; open: () => void }): ElementNode[] {
  // Nothing picked yet: the compare picker's own placeholder says what to do.
  if (review === null) return [];
  if (review === "loading") return [el("ui-spinner", { label: w.t("rv.loading") })];
  if (!review.ok || failureOf(w, review) !== null) return [notLoaded(w, "missing.review", hooks.retry)];
  const answer = review.value;
  if (answer.state !== "ok") return [el("ui-text", { tone: "warning", size: "small" }, [w.maybe(`rv.state.${answer.state}`, answer.message)]), el("ui-text", { emphasis: "low", size: "small" }, [answer.message])];
  return filesNodes(w, answer, hooks.open);
}

/** The counts, and the button that opens the review in the tab, where the files and their diffs are. */
function filesNodes(w: Words, r: ReviewOk, open: () => void): ElementNode[] {
  const p = progress(r.counts);
  const facts: ElementNode[] = [el("ui-text", { emphasis: "high", size: "small" }, [w.t("rv.viewedOf", { viewed: p.reviewed, total: p.total })])];
  if (p.modified > 0) facts.push(el("ui-text", { tone: "warning", size: "small" }, [w.t("rv.modified", { count: p.modified })]));
  const out: ElementNode[] = [el("ui-row", { gap: 2, align: "center", wrap: true }, facts)];
  if (r.files.length === 0) return [...out, el("ui-text", { emphasis: "low", size: "small" }, [w.t("rv.none")])];
  out.push(...listNotes(w, r), el("ui-row", {}, [el("ui-button", { size: "small", icon: "file-check" }, [w.t("rv.openReview")], { press: open })]));
  return out;
}

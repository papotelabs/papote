// What the Review pane (review.ts) draws under its compare picker, while it is not the list of a
// review open: the pickers' place while no branch is listed, the pull requests' status, and the
// review picked (its counts and Open the review, or why there is none). Pure builders: review.ts
// owns the state.

import { el, type ElementNode, type Outcome } from "@papote/plugin/view";
import type { Branches } from "../shared/branches.ts";
import type { PullsOk, Review, ReviewOk, ReviewRefused } from "../shared/review.ts";
import { failureOf, notLoaded } from "./failures.ts";
import { stateNotice } from "./parts.ts";
import { listNotes } from "./reviewHeader.ts";
import { progress } from "./reviewModel.ts";
import type { Words } from "./strings.ts";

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

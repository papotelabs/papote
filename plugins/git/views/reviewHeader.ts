// What the Review draws when there is no file to show (the review being read, not read, empty, or
// every file viewed: the end message), what its list lacks, and the +/− counts. Pure builders:
// reviewDiff.ts (the screen) and reviewRail.ts (the pane) own the state.

import { el, type ElementNode, type Outcome } from "@papote/plugin/view";
import type { Review, ReviewOk, ReviewSource } from "../shared/review.ts";
import { failureOf, notLoaded } from "./failures.ts";
import { allViewed, summarize, type Summary } from "./reviewTreeModel.ts";
import type { Words } from "./strings.ts";

/** What the screen shows in place of the list and the diff: the review being read, not read, in a state that has no file to list, or with no file changed. */
export function noFiles(w: Words, review: Outcome<Review> | null, reload: () => void): ElementNode[] {
  if (review === null) return [el("ui-spinner", { label: w.t("rv.loading") })];
  // The failure was told in a toast (reviewDiff.ts, `load`): here, what is missing.
  if (!review.ok || failureOf(w, review) !== null) return [notLoaded(w, "missing.review", reload)];
  const state = review.value;
  if (state.state !== "ok") return [el("ui-text", { tone: "warning" }, [w.maybe(`rv.state.${state.state}`, state.message)]), el("ui-text", { size: "small" }, [state.message])];
  return [el("ui-text", { emphasis: "low" }, [w.t("rv.none")])];
}

/** What the list lacks, said above it: the files past the limit, and those git's own answer was too long to name. */
export function listNotes(w: Words, r: ReviewOk): ElementNode[] {
  const note = (text: string): ElementNode => el("ui-text", { tone: "warning", size: "small" }, [text]);
  return [...(r.truncated ? [note(w.t("rv.truncated", { listed: r.files.length, total: r.total }))] : []), ...(r.more ? [note(w.t("cmp.more"))] : [])];
}

/** The counts as two texts: `+A` in green and `−D` in red. */
export function countTexts(w: Words, added: number, removed: number): ElementNode[] {
  return [el("ui-text", { tone: "success", size: "small" }, [w.t("rv.plus", { count: added })]), el("ui-text", { tone: "danger", size: "small" }, [w.t("rv.minus", { count: removed })])];
}

/** "6 of 14 files viewed" over its bar, then "+290 −27 in all" and "1 edited since viewed": the pane's progress. */
export function progressLines(w: Words, s: Summary): ElementNode[] {
  const text = w.t("rv.viewedOf", { viewed: s.viewed, total: s.total });
  // The bar has no width of its own in a row: it takes the full width of the stack, under the line.
  const bar = el("ui-progress", { label: w.t("rv.progressLabel"), value: s.viewed, max: Math.max(1, s.total), tone: s.total > 0 && s.viewed === s.total ? "success" : undefined, valueText: text });
  const totals: ElementNode[] = [...countTexts(w, s.added, s.removed), el("ui-text", { size: "small", emphasis: "low" }, [w.t("rv.inAll")])];
  if (s.edited > 0) totals.push(el("ui-text", { tone: "warning", size: "small" }, [w.t("rv.modified", { count: s.edited })]));
  return [el("ui-text", { emphasis: "high", size: "small" }, [text]), bar, el("ui-row", { gap: 1, align: "center", wrap: true }, totals)];
}

/** What the end message knows: the summary, and the pull request's address when the source is one. */
export interface EndFacts {
  summary: Summary;
  pull: { number: number; url: string } | null;
}

/** "All N files viewed", the totals, and the next step: the pull request on GitHub, when the review has its address. */
export function endState(w: Words, facts: EndFacts): ElementNode {
  const { summary, pull } = facts;
  const lines = w.t("rv.end.summary", { added: w.t("rv.plus", { count: summary.added }), removed: w.t("rv.minus", { count: summary.removed }) });
  const next: ElementNode[] = pull !== null && pull.url.startsWith("https://") ? [el("ui-link", { href: pull.url }, [w.t("rv.end.pull", { number: pull.number })])] : [];
  return el("ui-empty", { title: w.plural("rv.end", summary.total), text: `${lines} ${w.t("rv.end.again")}`, icon: "circle-check" }, next);
}

/**
 * The right side when no file of the list is shown (`current`: the address's, or none): the end
 * message once all are viewed, else that a file is to be picked, or that the address's is not in
 * this review, with the way on (`open`: to the first file not viewed, when there is one).
 */
export function noFile(w: Words, state: ReviewOk, current: string | null, source: ReviewSource | undefined, open: (() => void) | null): ElementNode {
  if (current === null && allViewed(state.files)) {
    return endState(w, { summary: summarize(state.files), pull: source?.kind === "pr" && state.pull !== undefined ? { number: source.number, url: state.pull.url } : null });
  }
  const said = el("ui-text", { emphasis: "low" }, [current === null ? w.t("rv.pick") : w.t("rv.diff.notInList", { path: current })]);
  if (open === null) return said;
  return el("ui-stack", { gap: 2 }, [said, el("ui-row", {}, [el("ui-button", { size: "small", icon: "arrow-right" }, [w.t("rv.diff.openFirst")], { press: open })])]);
}

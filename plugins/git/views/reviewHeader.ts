// What the Review screen draws around the list and the diff: the summary bar (files changed, the
// progress of the viewing, Unified | Split, Hide whitespace), the header of the file shown (its
// path, counts, the Viewed toggle, Open in editor, Previous and Next), and the end message once
// every file is viewed. Pure builders: reviewDiff.ts owns the state and passes what to do.

import { el, type DiffLayout, type ElementNode, type Outcome } from "@papote/plugin/view";
import type { Review, ReviewOk, ReviewRow, ReviewSource } from "../shared/review.ts";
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

/** What the summary bar shows and does. */
export interface SummaryHooks {
  layout: DiffLayout;
  hideWhitespace: boolean;
  setLayout(layout: DiffLayout): void;
  setHideWhitespace(on: boolean): void;
}

/** The counts as two texts: `+A` in green and `−D` in red. */
export function countTexts(w: Words, added: number, removed: number): ElementNode[] {
  return [el("ui-text", { tone: "success", size: "small" }, [w.t("rv.plus", { count: added })]), el("ui-text", { tone: "danger", size: "small" }, [w.t("rv.minus", { count: removed })])];
}

/** "N files changed +A −D", the progress bar "V / N viewed", the layout and Hide whitespace. */
export function summaryBar(w: Words, s: Summary, hooks: SummaryHooks): ElementNode {
  const facts = el("ui-row", { gap: 2, align: "center" }, [el("ui-text", { emphasis: "high" }, [w.plural("rv.files", s.total)]), ...countTexts(w, s.added, s.removed)]);
  const text = w.t("rv.viewedOf", { viewed: s.viewed, total: s.total });
  // The bar has no width of its own in a row: it takes the full width of the stack, under the line.
  const bar = el("ui-progress", { label: w.t("rv.progressLabel"), value: s.viewed, max: Math.max(1, s.total), tone: s.total > 0 && s.viewed === s.total ? "success" : undefined, valueText: text });
  const progress = el("ui-text", { size: "small", emphasis: "low" }, [text]);
  const layout = el("ui-segmented", { label: w.t("layout"), collapse: true, value: hooks.layout, options: [{ value: "inline", label: w.t("unified") }, { value: "split", label: w.t("split") }] }, [], {
    change: ({ value }) => hooks.setLayout(value === "inline" ? "inline" : "split"),
  });
  const whitespace = el("ui-switch", { label: w.t("rv.hideWs"), checked: hooks.hideWhitespace }, [], { change: ({ checked }) => hooks.setHideWhitespace(checked) });
  const line = el("ui-row", { gap: 4, align: "center", wrap: true, justify: "between" }, [facts, progress, el("ui-row", { gap: 3, align: "center" }, [layout, whitespace])]);
  return el("ui-stack", { gap: 2 }, [line, bar]);
}

/** What the header of the file shown does. */
export interface FileHooks {
  viewed: boolean;
  hasPrevious: boolean;
  hasNext: boolean;
  /** The file is gone from the new side, so there is nothing to open in the editor. */
  deleted: boolean;
  setViewed(on: boolean): void;
  openEditor(): void;
  previous(): void;
  next(): void;
}

/** The path, its +/− counts, the Viewed toggle, Open in editor, Previous and Next. */
export function fileHeader(w: Words, file: ReviewRow, hooks: FileHooks): ElementNode {
  const path = el("ui-text", { emphasis: "high", truncate: true }, [file.path]);
  const title = el("ui-row", { gap: 2, align: "center" }, [path, ...(file.binary === true ? [] : countTexts(w, file.added ?? 0, file.removed ?? 0))]);
  const viewed = el("ui-switch", { label: w.t("rv.diff.viewed"), checked: hooks.viewed }, [], { change: ({ checked }) => hooks.setViewed(checked) });
  const editor = el("ui-button", { size: "small", icon: "file-pen", disabled: hooks.deleted }, [w.t("openInEditor")], { press: () => hooks.openEditor() });
  const previous = el("ui-icon-button", { icon: "arrow-up", label: w.t("rv.diff.prev"), size: "small", disabled: !hooks.hasPrevious }, [], { press: () => hooks.previous() });
  const next = el("ui-icon-button", { icon: "arrow-down", label: w.t("rv.diff.next"), size: "small", disabled: !hooks.hasNext }, [], { press: () => hooks.next() });
  return el("ui-row", { gap: 3, align: "center", wrap: true, justify: "between" }, [title, el("ui-row", { gap: 2, align: "center" }, [viewed, editor, previous, next])]);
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

/** The right side when no file of the list is shown (`current`: the address's, or none): the end message once all are viewed, else that a file is to be picked, or that the address's is not in this review. */
export function noFile(w: Words, state: ReviewOk, current: string | null, source: ReviewSource | undefined): ElementNode {
  if (current === null && allViewed(state.files)) {
    return endState(w, { summary: summarize(state.files), pull: source?.kind === "pr" && state.pull !== undefined ? { number: source.number, url: state.pull.url } : null });
  }
  return el("ui-text", { emphasis: "low" }, [current === null ? w.t("rv.pick") : w.t("rv.diff.notInList", { path: current })]);
}

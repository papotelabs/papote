// The Search side's nodes that hold no state of their own (searchSide.ts keeps the state): a file
// row of the results (also Find references'), the block under the summary row for each outcome
// (searchState.ts), the summary's lead, and the option toggles.

import { el, insert, notLoadedPage, remove, type ElementNode, type MutationRecord, type ToolbarItem, type WireElement } from "@papote/plugin/view";
import { iconOf } from "./address.ts";
import { cutStart, fileName, folderBudget, folderOf, summaryOf, type Outcome } from "./searchState.ts";
import type { Strings } from "./strings.ts";

/** What a file row shows. */
export interface FileRow {
  index: number;
  key: string;
  path: string;
  count: number;
  expanded: boolean;
  dim: boolean;
}

/**
 * A file row: its name first, then its folder dimmed and cut at its start, then its count. A tree
 * row draws no `detail`, and its children's box never shrinks: the folder gets only the characters
 * the name leaves (`folderBudget`), so the name is the last cut.
 */
export function fileRowNode(s: Strings, r: FileRow): ElementNode<"ui-list-item"> {
  const name = fileName(r.path);
  const folder = folderOf(r.path);
  const room = folderBudget(name);
  const children = [
    ...(folder === "" || room === 0 ? [] : [el("ui-text", { emphasis: "low", size: "small" }, [cutStart(folder, room)])]),
    el("ui-badge", {}, [s.count(r.count)]),
  ];
  const props = { index: r.index, key: r.key, depth: 0, label: name, icon: iconOf(r.path, false), expandable: true, expanded: r.expanded };
  return el("ui-list-item", r.dim ? { ...props, dim: true } : props, children);
}

/** Match case and Regular expression, as icon-only toggles named in full (`aria-pressed`). */
export function optionItems(s: Strings, caseSensitive: boolean, regex: boolean): ToolbarItem[] {
  return [
    { key: "case", label: s.t("matchCase"), icon: "case-sensitive", iconOnly: true, pressed: caseSensitive },
    { key: "regex", label: s.t("regex"), icon: "regex", iconOnly: true, pressed: regex },
  ];
}

/** What the summary row and the block under it show, besides the results. */
export interface StatusView {
  outcome: Outcome;
  searching: boolean;
  /** Why the regular expression was refused; null when it was not. */
  regexError: string | null;
  /** A failure to list a file's lines, or results dropped for a file gone from disk: said under the count, with Search again, until the next search. */
  note: string | null;
  /** The root's recent searches, newest first. */
  recents: readonly string[];
}

/** What the buttons of the block under the summary row do. */
export interface StatusActions {
  recent(query: string): void;
  plainText(): void;
  matchCaseOff(): void;
  retry(): void;
}

/**
 * The summary's lead: a spinner while searching, else the count (or the state). The spinner draws
 * its `label` as visible text, which is the "Searching…" said once (and announced); the count's
 * text is then left out.
 */
export function leadNodes(s: Strings, v: StatusView): ElementNode[] {
  if (v.searching) return [el("ui-spinner", { label: s.t("searching") })];
  return [el("ui-text", { emphasis: "low", size: "small", truncate: true }, [summaryOf(s, v.outcome, false)])];
}

/** What `leadNodes` draws, as a key: the lead is drawn again only when it changes. */
export const leadKey = (v: StatusView): string => JSON.stringify([v.searching, v.outcome]);

/** What `statusNodes` draws, as a key: the block is drawn again only when it changes. */
export function statusKey(v: StatusView): string {
  const idle = v.outcome.kind === "idle";
  return JSON.stringify([v.regexError !== null, v.outcome, v.note, idle && v.searching, idle && !v.searching ? v.recents : null]);
}

/** The block under the summary row: the start, no result, a cut or failed search, a bad regex. */
export function statusNodes(s: Strings, v: StatusView, act: StatusActions): ElementNode[] {
  if (v.regexError !== null) {
    // The reason is the field's `error`; the last good results stay below, dimmed.
    // A button that looks like one (not `emphasis: "low"`, which draws as plain text), as Turn off Match case.
    return [el("ui-row", { gap: 1 }, [el("ui-button", { size: "small" }, [s.t("searchPlain")], { press: () => act.plainText() })])];
  }
  const o = v.outcome;
  // `compact`: the side's results pane may be short (a file open below it); a centred, tall empty
  // state would push its words, its button and the recent searches out of view.
  switch (o.kind) {
    case "idle":
      // A first search running: the start page goes at once, the summary row says "Searching…".
      if (v.searching) return [];
      return [el("ui-empty", { icon: "search", title: s.t("searchStartTitle"), text: s.t("searchStartText"), compact: true }), ...recentNodes(s, v.recents, act)];
    case "none": {
      const off = o.caseSensitive ? [el("ui-button", { size: "small" }, [s.t("matchCaseOff")], { press: () => act.matchCaseOff() })] : [];
      // The last results gone from disk (`note`) leave none: said above the empty state.
      return [...noteNodes(s, v.note, act), el("ui-empty", { icon: "search", title: s.t("searchNoneTitle", { query: o.query }), text: s.t(o.caseSensitive ? "searchNoneCase" : "searchNoneText"), compact: true }, off)];
    }
    case "failed":
      // The reason is told in a toast (searchSide.ts); the place says what is missing, with Retry.
      return [notLoadedPage(s.t("searchNotLoaded"), { label: s.t("searchRetry"), run: () => act.retry() }, { compact: true })];
    default: {
      const lines = [
        ...(o.moreFiles > 0 ? [s.t("searchCut", { files: s.plural("files", o.listed), more: s.plural("moreFilesMatch", o.moreFiles) })] : []),
        ...(o.partial ? [s.t("searchPartial")] : []),
      ];
      const cut = lines.length === 0 ? [] : [el("ui-callout", { tone: "warning" }, lines.map((l) => el("ui-text", {}, [l])))];
      return [...noteNodes(s, v.note, act), ...cut];
    }
  }
}

/** A file's lines that could not be listed: said under the count, which stays, with Search again. */
function noteNodes(s: Strings, note: string | null, act: StatusActions): ElementNode[] {
  if (note === null) return [];
  return [el("ui-callout", { tone: "warning" }, [el("ui-text", {}, [note]), el("ui-button", { size: "small" }, [s.t("searchAgain")], { press: () => act.retry() })])];
}

function recentNodes(s: Strings, recents: readonly string[], act: StatusActions): ElementNode[] {
  if (recents.length === 0) return [];
  const chips = recents.map((q) => el("ui-chip", { icon: "clock", size: "small", mono: true, label: q, maxWidth: 16 }, [], { press: () => act.recent(q) }));
  return [el("ui-stack", { gap: 1 }, [el("ui-text", { emphasis: "low", size: "small" }, [s.t("searchRecent")]), el("ui-row", { gap: 1, wrap: true }, chips)])];
}

/** The records that replace the `count` children of `parent` with `nodes`. */
export function replaceChildren(parent: WireElement, count: number, nodes: readonly ElementNode[]): MutationRecord[] {
  return [...Array.from({ length: count }, () => remove(parent, 0)), ...nodes.map((n, i) => insert(parent, i, n))];
}

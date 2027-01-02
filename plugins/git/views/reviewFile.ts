// The Review screen around the file's diff (reviewDiff.ts owns the state; these only draw): the
// header of the file shown (its letter, its path, Viewed, Unified | Split, and ⋯ with Hide
// whitespace, Open in editor, Refresh, and at compact size the layouts), the line under it (‹ File 9 of 14 ›, the file's +/−, the
// two sides, "Change 2 of 2" with ↑ ↓) and the bar at the bottom ("8 files left to view", Skip,
// "Viewed, next: …"). The list of files is the Review pane's, in the rail.

import { el, insert, nameOf, remove, type DiffLayout, type ElementNode, type ToolbarItem } from "@papote/plugin/view";
import type { ReviewRow } from "../shared/review.ts";
import { layoutItems } from "./diffControls.ts";
import { pageHead } from "./parts.ts";
import { reviewTone } from "./reviewTree.ts";
import type { Words } from "./strings.ts";

/** The header's actions, by key. */
export type HeadAction = "files" | "whitespace" | "editor" | "refresh" | "history";

export interface HeadFacts {
  /** The file shown; null on the end screen or while none is. */
  row: ReviewRow | null;
  /** The title when no file is shown: "Review", or the commit, with its subject (`meta`) then. */
  title: string;
  meta: string | null;
  viewed: boolean;
  /** The file shown may be marked: its diff, or what stands in its place, is on screen. */
  markable: boolean;
  /** The layout shown: at compact size the one picked in the ⋯ menu, else Unified (model.ts `shownLayout`). */
  layout: DiffLayout;
  /** The view is at compact size: the layouts are in the ⋯ menu, not beside Viewed. */
  compact: boolean;
  hideWhitespace: boolean;
  /** A commit the History opened: History goes back to it. */
  history: boolean;
}

export interface HeadHooks {
  setViewed(on: boolean): void;
  setLayout(layout: DiffLayout): void;
  press(key: HeadAction): void;
  /** Another key of the ⋯ menu: at compact size, a layout (diffControls.ts `layoutItems`). */
  menu(key: string): void;
}

const ACTIONS: readonly string[] = ["files", "whitespace", "editor", "refresh", "history"];

/** The header of the file shown, and its Viewed switch (null when no file is), which a mark sets in place. */
export function fileHead(w: Words, f: HeadFacts, hooks: HeadHooks): { head: ElementNode<"ui-page-header">; viewed: ElementNode<"ui-switch"> | null } {
  const row = f.row;
  const items: ToolbarItem[] = [];
  if (f.history) items.push({ key: "history", label: w.t("rv.commit.history"), icon: "arrow-left", show: "auto" });
  items.push({ key: "files", label: w.t("rv.showFiles"), icon: "list-tree", iconOnly: true, show: "auto" });
  if (row !== null) {
    items.push({ key: "whitespace", label: w.t("rv.hideWs"), icon: "pilcrow", pressed: f.hideWhitespace, show: "menu" });
    items.push({ key: "editor", label: w.t("openInEditor"), icon: "file-pen", disabled: row.letter.startsWith("D"), show: "menu" });
  }
  items.push({ key: "refresh", label: w.t("refreshLabel"), icon: "refresh-cw", show: "menu" });
  if (row !== null && f.compact) items.push(...layoutItems(w, f.layout));
  const layout = el("ui-segmented", { label: w.t("layout"), collapse: true, value: f.layout, options: [{ value: "inline", label: w.t("unified") }, { value: "split", label: w.t("split") }] }, [], {
    change: ({ value }) => hooks.setLayout(value === "inline" ? "inline" : "split"),
  });
  const viewed = row === null ? null : el("ui-switch", { label: w.t("rv.diff.viewed"), checked: f.viewed, disabled: !f.viewed && !f.markable }, [], { change: ({ checked }) => hooks.setViewed(checked) });
  const bar = {
    label: w.t("actionsLabel"),
    overflowLabel: w.t("moreActions"),
    items,
    // With no file shown (every file viewed, a path the review lacks) there is no diff to lay out.
    controls: viewed === null ? [] : f.compact ? [viewed] : [viewed, layout],
    press: (key: string) => { if (ACTIONS.includes(key)) hooks.press(key as HeadAction); else hooks.menu(key); },
  };
  if (row === null) return { head: pageHead({ title: f.title, ...(f.meta === null ? {} : { meta: f.meta }) }, [], bar), viewed: null };
  const props = { title: row.path, truncate: "middle" as const, badge: { label: row.letter, tone: reviewTone(row.letter) }, ...(row.from === undefined ? {} : { meta: w.t("rv.renamedFrom", { from: row.from }) }) };
  return { head: pageHead(props, [], bar), viewed };
}

export interface NavFacts {
  /** The file's place in the list's order, from 0; -1 when the list's filter leaves it out. */
  at: number;
  count: number;
  added: number;
  removed: number;
  /** The two sides' names, once the file is read; null before. */
  sides: { a: string; b: string } | null;
  /** A diff is drawn: its changes can be stepped through. */
  diff: boolean;
}

export interface NavHooks {
  step(delta: 1 | -1): void;
  hunk(delta: 1 | -1): void;
}

/** "‹ File 9 of 14 ›", the file's +/−, the two sides, and "Change 2 of 2 ↑ ↓" (`change`: the text node's box, which the diff's `current` fills). */
export function navLine(w: Words, f: NavFacts, change: ElementNode<"ui-text">, hooks: NavHooks): ElementNode<"ui-row"> {
  // Off at the ends of the list; a file the filter leaves out steps to the list's first or last file.
  const end = (delta: 1 | -1): boolean => f.count === 0 || (f.at >= 0 && (delta === 1 ? f.at >= f.count - 1 : f.at === 0));
  const stepper = (delta: 1 | -1): ElementNode =>
    el("ui-icon-button", { icon: delta === 1 ? "chevron-right" : "chevron-left", label: w.t(delta === 1 ? "rv.diff.next" : "rv.diff.prev"), size: "small", disabled: end(delta) }, [], { press: () => hooks.step(delta) });
  const place = f.at < 0 ? w.plural("rv.nav.outside", f.count) : w.t("rv.nav.of", { at: f.at + 1, count: f.count });
  const left: ElementNode[] = [el("ui-row", { gap: 0, align: "center" }, [stepper(-1), el("ui-text", { size: "small" }, [place]), stepper(1)])];
  left.push(el("ui-text", { tone: "success", size: "small" }, [w.t("rv.plus", { count: f.added })]), el("ui-text", { tone: "danger", size: "small" }, [w.t("rv.minus", { count: f.removed })]));
  if (f.sides !== null) {
    left.push(el("ui-text", { size: "small", emphasis: "low" }, [w.t("rv.legend", { a: f.sides.a, b: f.sides.b })]));
  }
  const right: ElementNode[] = !f.diff ? [] : [
    change,
    el("ui-icon-button", { icon: "arrow-up", label: w.t("rv.change.prev"), size: "small" }, [], { press: () => hooks.hunk(-1) }),
    el("ui-icon-button", { icon: "arrow-down", label: w.t("rv.change.next"), size: "small" }, [], { press: () => hooks.hunk(1) }),
  ];
  return el("ui-row", { gap: 3, align: "center", justify: "between", wrap: true, padInline: 3 }, [el("ui-row", { gap: 3, align: "center", wrap: true }, left), el("ui-row", { gap: 1, align: "center" }, right)]);
}

/** "Change 2 of 2", or how many there are while the cursor is on none. */
export function changeText(w: Words, index: number, count: number): string {
  if (count === 0) return w.t("rv.change.none");
  return index < 0 ? w.plural("rv.change.count", count) : w.t("rv.change.of", { at: index + 1, count });
}

export interface BarFacts {
  /** The files not viewed yet (edited ones included) in the list's order, the one Viewed, next walks. */
  left: number;
  /** The list's filter leaves out some files not viewed: the count is the filter's. */
  filtered: boolean;
  /** The next file not viewed after the one shown; null when none is. */
  next: string | null;
  viewed: boolean;
  /** The file shown may be marked (its diff, or what stands in its place, is on screen), or is viewed already. */
  ready: boolean;
}

export interface BarHooks {
  skip(): void;
  viewedNext(): void;
}

/** The records that put `node` in place of child `index` of `parent`: a part of the screen drawn again, the rest kept. */
export function refillAt(parent: ElementNode, index: number, node: ElementNode) {
  return [remove(parent, index), insert(parent, index, node)];
}

/** A button with its key beside it, as the keys' hint. */
function keyed(button: ElementNode, key: string): ElementNode {
  return el("ui-row", { gap: 1, align: "center" }, [button, el("ui-code", {}, [key])]);
}

/** "8 files left to view" (or "5 left in this filter"), or that all are viewed. */
function leftText(w: Words, f: BarFacts): string {
  if (f.left === 0) return w.t(f.filtered ? "rv.allViewedFiltered" : "rv.allViewed");
  return w.plural(f.filtered ? "rv.leftFiltered" : "rv.left", f.left);
}

/** The bar at the bottom: how many files are left, Skip (`n`) while there is a file to skip to, and the main action (`v`) while it does something. */
export function bottomBar(w: Words, f: BarFacts, hooks: BarHooks): ElementNode<"ui-row"> {
  const left = el("ui-text", { size: "small", emphasis: "low" }, [leftText(w, f)]);
  const actions: ElementNode[] = f.next === null ? [] : [keyed(el("ui-button", { size: "small", emphasis: "low" }, [w.t("rv.skip")], { press: () => hooks.skip() }), "n")];
  const label = f.viewed ? (f.next === null ? null : w.t("rv.nextUnviewed", { name: nameOf(f.next) })) : f.next === null ? w.t("rv.viewedLast") : w.t("rv.viewedNext", { name: nameOf(f.next) });
  // Off while the file's diff is read: a mark is only ever of what was on screen.
  if (label !== null) actions.push(keyed(el("ui-button", { size: "small", tone: "primary", icon: "check", disabled: !f.ready }, [label], { press: () => hooks.viewedNext() }), "v"));
  return el("ui-row", { gap: 3, align: "center", justify: "between", wrap: true, padInline: 3, padBlock: 2 }, [left, el("ui-row", { gap: 3, align: "center", wrap: true }, actions)]);
}

// The branch switcher's lists, without the view: a short top list (Favorites, then Recent) and
// the rest in sections the person unfolds (Local branches, Worktrees, Remote branches), each with
// its count; while a filter is typed, one flat list of every match instead. Every branch and
// conversation worktree row carries a star (the listbox option's `toggle`).

import type { ChoiceOption, ListboxGroup } from "@papote/plugin/view";
import type { BranchesOk, LocalBranch } from "../shared/branches.ts";
import type { WorktreesOk } from "../shared/worktrees.ts";
import { LOCAL_GROUP, REMOTE_GROUP, localOption, localValue, matches, parseValue, remoteOption } from "./branchModel.ts";
import { favoriteValues, recentValues } from "./branchPicks.ts";
import type { Words } from "./strings.ts";
import { MAIN_VALUE, WORKTREE_GROUP, matchingWorktrees, parseWorktreeValue, worktreeOption, worktreeOptions, worktreeValue } from "./worktreeModel.ts";

export const FAVORITES_GROUP = "favorites";
export const RECENT_GROUP = "recent";

/** What the lists are drawn from. */
export interface ListsState {
  w: Words;
  b: BranchesOk;
  trees: WorktreesOk | null;
  favorites: readonly string[];
  history: readonly string[];
  /** Switch, Create and Track are off (an operation, a write under way, a worktree looked at). */
  off: boolean;
  now: number;
  /** The worktree looked at, or null for the main checkout. */
  viewed: string | null;
  filter: string;
}

export type SectionKey = "local" | "worktrees" | "remote";

/** A section: its heading (`label`, `detail` its count) and its listbox. */
export interface Section {
  key: SectionKey;
  label: string;
  detail: string;
  listLabel: string;
  value: string;
  options: ChoiceOption[];
}

export type Lists =
  | { kind: "sections"; value: string; picks: ChoiceOption[]; groups: ListboxGroup[]; sections: Section[]; empty: string | null }
  | { kind: "flat"; value: string; options: ChoiceOption[]; groups: ListboxGroup[]; empty: string | null };

/** The row with its star: pressed when it is a favourite. */
export function withStar(w: Words, option: ChoiceOption, favorites: readonly string[]): ChoiceOption {
  const pressed = favorites.includes(option.value);
  return { ...option, toggle: { label: w.t(pressed ? "br.unstar" : "br.star", { name: option.label }), pressed } };
}

/** The row a kept value names, under `group`, or null when the lists lack it. */
export function pickOption(s: ListsState, value: string, group: string): ChoiceOption | null {
  const picked = parseValue(value);
  let option: ChoiceOption | null = null;
  if (picked?.kind === "local") {
    const l = s.b.local.find((x) => x.name === picked.name);
    if (l) option = localOption(s.w, l, s.off);
  } else if (picked?.kind === "remote") {
    const r = s.b.remote.find((x) => x.ref === picked.name);
    if (r) option = remoteOption(s.w, r, s.off, s.now);
  } else {
    const slug = parseWorktreeValue(value);
    const row = typeof slug === "string" ? s.trees?.worktrees.find((r) => r.slug === slug) : undefined;
    if (row) option = worktreeOption(s.w, row);
  }
  return option ? withStar(s.w, { ...option, group }, s.favorites) : null;
}

/** `5`, or `5 of 12` when the backend listed fewer than there are. */
function countWords(w: Words, shown: number, total: number): string {
  return shown < total ? w.t("br.shown", { shown, total }) : w.t("br.count", { count: total });
}

/** Whether a row can carry a star: a branch, or a conversation's worktree still there. */
const starrable = (o: ChoiceOption): boolean => parseValue(o.value) !== null || (typeof parseWorktreeValue(o.value) === "string" && o.disabled !== true);

const star = (s: ListsState, options: ChoiceOption[]): ChoiceOption[] => options.map((o) => (starrable(o) ? withStar(s.w, o, s.favorites) : o));

/** The branches held by another worktree that the Worktrees rows do not already name. */
function lockedRows(s: ListsState, locked: LocalBranch[]): ChoiceOption[] {
  const named = new Set((s.trees?.worktrees ?? []).map((r) => r.branch));
  return locked.filter((l) => !named.has(l.name)).map((l) => localOption(s.w, l, s.off));
}

function worktreesSection(s: ListsState, locked: LocalBranch[]): Section | null {
  const extra = lockedRows(s, locked);
  const trees = s.trees;
  const rows = trees ? [...worktreeOptions(s.w, trees, ""), ...extra] : extra;
  const shown = (trees?.worktrees.length ?? 0) + extra.length;
  const total = (trees?.total ?? 0) + extra.length;
  if (total === 0 && s.viewed === null) return null;
  return {
    key: "worktrees",
    label: s.w.t("wt.section"),
    detail: countWords(s.w, shown, total),
    listLabel: trees ? s.w.t("wt.listLabel") : s.w.t("br.lockedLabel"),
    value: s.viewed === null ? MAIN_VALUE : worktreeValue(s.viewed),
    options: star(s, rows),
  };
}

function sections(s: ListsState, current: string): Section[] {
  const b = s.b;
  const free = b.local.filter((l) => l.worktree === null);
  const locked = b.local.filter((l) => l.worktree !== null);
  const out: Section[] = [];
  if (free.length > 0) {
    out.push({
      key: "local",
      label: s.w.t("br.local"),
      detail: countWords(s.w, free.length, b.localTotal - locked.length),
      listLabel: s.w.t("br.localLabel"),
      value: current,
      options: star(s, free.map((l) => localOption(s.w, l, s.off))),
    });
  }
  const trees = worktreesSection(s, locked);
  if (trees) out.push(trees);
  if (b.remote.length > 0) {
    out.push({
      key: "remote",
      label: s.w.t("br.remote"),
      detail: countWords(s.w, b.remote.length, b.remoteTotal),
      listLabel: s.w.t("br.remoteLabel"),
      value: current,
      options: star(s, b.remote.map((r) => remoteOption(s.w, r, s.off, s.now))),
    });
  }
  return out;
}

/** Every branch and worktree matching the filter, in one list under the kinds' headings. */
function flat(s: ListsState, current: string): Lists {
  const { w, b } = s;
  const locals = b.local.filter((l) => matches(s.filter, l.name));
  const trees = s.trees ? matchingWorktrees(s.trees, s.filter) : [];
  const remotes = b.remote.filter((r) => matches(s.filter, r.ref));
  const options = star(s, [
    ...locals.map((l) => localOption(w, l, s.off)),
    ...trees.map((r) => worktreeOption(w, r)),
    ...remotes.map((r) => remoteOption(w, r, s.off, s.now)),
  ]);
  const groups: ListboxGroup[] = [
    { key: LOCAL_GROUP, label: w.t("br.local"), trailing: String(locals.length) },
    { key: WORKTREE_GROUP, label: w.t("wt.section"), trailing: String(trees.length) },
    { key: REMOTE_GROUP, label: w.t("br.remote"), trailing: w.t("br.remoteNote") },
  ];
  return { kind: "flat", value: current, options, groups, empty: options.length === 0 ? w.t("br.noMatch", { filter: s.filter }) : null };
}

/** The lists the dropdown shows: sections with the top list, or the filter's flat results. */
export function lists(s: ListsState): Lists {
  const current = s.b.branch !== null && !s.b.detached ? localValue(s.b.branch) : "";
  if (s.filter.trim() !== "") return flat(s, current);
  const favorites = favoriteValues(s.favorites, s.b, s.trees);
  const recent = recentValues(s.history, s.favorites, s.b, s.trees);
  const picks = [
    ...favorites.map((v) => pickOption(s, v, FAVORITES_GROUP)),
    ...recent.map((v) => pickOption(s, v, RECENT_GROUP)),
  ].filter((o): o is ChoiceOption => o !== null);
  const groups: ListboxGroup[] = [
    { key: FAVORITES_GROUP, label: s.w.t("br.favorites"), trailing: String(favorites.length) },
    { key: RECENT_GROUP, label: s.w.t("br.recent"), trailing: s.w.t("br.recentNote") },
  ];
  return { kind: "sections", value: current, picks, groups, sections: sections(s, current), empty: s.b.local.length === 0 ? s.w.t("br.none") : null };
}

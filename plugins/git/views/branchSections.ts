// The branch selector's lists, without the view: a short top list (Favorites, then Recent) and
// the rest in sections the person unfolds (Local branches, In worktrees, Remote branches), each
// with its count; while a filter is typed, one flat list of every match instead. Every branch row
// carries a star (the listbox option's `toggle`). The worktrees themselves are the folder
// selector's (folderModel.ts): here only their branches show, locked, since git checks a branch out
// in one place at a time. In a conversation's worktree the whole lists are locked (`locked`):
// every row is off with a lock and no star, there to be read, not chosen.

import type { ChoiceOption, ListboxGroup } from "@papote/plugin/view";
import type { BranchesOk } from "../shared/branches.ts";
import { LOCAL_GROUP, REMOTE_GROUP, localOption, localValue, matches, parseValue, remoteOption } from "./branchModel.ts";
import { favoriteValues, recentValues } from "./branchPicks.ts";
import type { Words } from "./strings.ts";
import { LOCK_ICON } from "./worktreeModel.ts";

export const FAVORITES_GROUP = "favorites";
export const RECENT_GROUP = "recent";

/** What the lists are drawn from. */
export interface ListsState {
  w: Words;
  b: BranchesOk;
  favorites: readonly string[];
  history: readonly string[];
  /** Switch, Create and Track are off (an operation, a write under way, a worktree looked at). */
  off: boolean;
  /** A conversation's worktree is looked at: its branch is its own, so no row can be chosen. */
  locked: boolean;
  now: number;
  filter: string;
}

/** `locked`: the branches another worktree has checked out. */
export type SectionKey = "local" | "locked" | "remote";

/** A section: its heading (`label`, `detail` its count) and its listbox. */
export interface Section {
  key: SectionKey;
  label: string;
  detail: string;
  listLabel: string;
  value: string;
  options: ChoiceOption[];
}

/**
 * `label`: the accessible name of the top list (the favourites and recent rows, or the filter's
 * matches). `locked`: the listboxes are drawn disabled, a conversation's worktree being looked at.
 */
export type Lists =
  | { kind: "sections"; label: string; value: string; locked: boolean; picks: ChoiceOption[]; groups: ListboxGroup[]; sections: Section[]; empty: string | null }
  | { kind: "flat"; label: string; value: string; locked: boolean; options: ChoiceOption[]; groups: ListboxGroup[]; empty: string | null };

/** The lists' accessible names in a conversation's worktree, where no row can be chosen. */
const LOCKED_NAMES = { "br.picksLabel": "br.picksLocked", "br.localLabel": "br.localLocked", "br.remoteLabel": "br.remoteLocked", "br.listLabel": "br.listLocked" } as const;

/** A list's accessible name: what choosing a row does, or, in a worktree, that it is locked. */
function named(s: ListsState, key: keyof typeof LOCKED_NAMES): string {
  return s.w.t(s.locked ? LOCKED_NAMES[key] : key);
}

/** The row with its star: pressed when it is a favourite. */
export function withStar(w: Words, option: ChoiceOption, favorites: readonly string[]): ChoiceOption {
  const pressed = favorites.includes(option.value);
  return { ...option, toggle: { label: w.t(pressed ? "br.unstar" : "br.star", { name: option.label }), pressed } };
}

/**
 * A row as the lists show it: with its star, or, in a conversation's worktree, off with a lock
 * where its icon was (the current branch keeps its check) and no star to press.
 */
function shown(s: ListsState, option: ChoiceOption): ChoiceOption {
  if (!s.locked) return withStar(s.w, option, s.favorites);
  return { ...option, icon: LOCK_ICON, disabled: true };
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
  }
  return option ? shown(s, { ...option, group }) : null;
}

/** `5`, or `5 of 12` when the backend listed fewer than there are. */
export function countWords(w: Words, listed: number, total: number): string {
  return listed < total ? w.t("br.shown", { shown: listed, total }) : w.t("br.count", { count: total });
}

function sections(s: ListsState, current: string): Section[] {
  const b = s.b;
  const free = b.local.filter((l) => l.worktree === null);
  const held = b.local.filter((l) => l.worktree !== null);
  const out: Section[] = [];
  if (free.length > 0) {
    out.push({
      key: "local",
      label: s.w.t("br.local"),
      detail: countWords(s.w, free.length, b.localTotal - held.length),
      listLabel: named(s, "br.localLabel"),
      value: current,
      options: free.map((l) => shown(s, localOption(s.w, l, s.off))),
    });
  }
  if (held.length > 0) {
    out.push({
      key: "locked",
      label: s.w.t("br.lockedSection"),
      detail: s.w.t("br.count", { count: held.length }),
      listLabel: s.w.t("br.lockedLabel"),
      value: current,
      options: held.map((l) => shown(s, localOption(s.w, l, s.off))),
    });
  }
  if (b.remote.length > 0) {
    out.push({
      key: "remote",
      label: s.w.t("br.remote"),
      detail: countWords(s.w, b.remote.length, b.remoteTotal),
      listLabel: named(s, "br.remoteLabel"),
      value: current,
      options: b.remote.map((r) => shown(s, remoteOption(s.w, r, s.off, s.now))),
    });
  }
  return out;
}

/** Every branch matching the filter, in one list under the kinds' headings. */
function flat(s: ListsState, current: string): Lists {
  const { w, b } = s;
  const locals = b.local.filter((l) => matches(s.filter, l.name));
  const remotes = b.remote.filter((r) => matches(s.filter, r.ref));
  const options = [...locals.map((l) => localOption(w, l, s.off)), ...remotes.map((r) => remoteOption(w, r, s.off, s.now))].map((o) => shown(s, o));
  const groups: ListboxGroup[] = [
    { key: LOCAL_GROUP, label: w.t("br.local"), trailing: String(locals.length) },
    { key: REMOTE_GROUP, label: w.t("br.remote"), trailing: w.t("br.remoteNote") },
  ];
  return { kind: "flat", label: named(s, "br.listLabel"), value: current, locked: s.locked, options, groups, empty: options.length === 0 ? w.t("br.noMatch", { filter: s.filter }) : null };
}

/** The lists the dropdown shows: sections with the top list, or the filter's flat results. */
export function lists(s: ListsState): Lists {
  const current = s.b.branch !== null && !s.b.detached ? localValue(s.b.branch) : "";
  if (s.filter.trim() !== "") return flat(s, current);
  const favorites = favoriteValues(s.favorites, s.b);
  const recent = recentValues(s.history, s.favorites, s.b);
  const picks = [
    ...favorites.map((v) => pickOption(s, v, FAVORITES_GROUP)),
    ...recent.map((v) => pickOption(s, v, RECENT_GROUP)),
  ].filter((o): o is ChoiceOption => o !== null);
  const groups: ListboxGroup[] = [
    { key: FAVORITES_GROUP, label: s.w.t("br.favorites"), trailing: String(favorites.length) },
    { key: RECENT_GROUP, label: s.w.t("br.recent"), trailing: s.w.t("br.recentNote") },
  ];
  return { kind: "sections", label: named(s, "br.picksLabel"), value: current, locked: s.locked, picks, groups, sections: sections(s, current), empty: s.b.local.length === 0 ? s.w.t("br.none") : null };
}

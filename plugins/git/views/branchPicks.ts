// The branch switcher's favourites and recent rows (the dropdown's top list): which rows they
// hold, and where they are kept. Both are lists of listbox values (`local:x`, `remote:origin/x`,
// `wt:<slug>`), kept in the view's own store (`viewState`), which Papote keeps per plugin and
// workspace across restarts: a workspace has one repository, and its worktrees share its branches.

import { viewState } from "@papote/plugin/view";
import type { BranchesOk } from "../shared/branches.ts";
import type { WorktreesOk } from "../shared/worktrees.ts";
import { localValue, parseValue } from "./branchModel.ts";
import { parseWorktreeValue } from "./worktreeModel.ts";

/** How many recent rows the top list shows. */
export const RECENT_SHOWN = 5;
/** How many uses are kept: more than shown, so a branch deleted or starred leaves room for the next. */
export const HISTORY_MAX = 20;
/** How many favourites are kept: a long branch name is about 270 bytes, and a value at most 16 KiB. */
export const FAVORITES_MAX = 50;
export const FAVORITES_KEY = "branch.favorites";
export const HISTORY_KEY = "branch.recent";

/** Whether `value` names a row the lists make: a local or remote branch, or a conversation's worktree. */
export function isPickValue(value: string): boolean {
  return parseValue(value) !== null || typeof parseWorktreeValue(value) === "string";
}

/** A kept list read back: its strings that name a row, once each, at most `max`. */
export function valueList(kept: unknown, max: number): string[] {
  if (!Array.isArray(kept)) return [];
  const out: string[] = [];
  for (const v of kept) if (typeof v === "string" && isPickValue(v) && !out.includes(v)) out.push(v);
  return out.slice(0, max);
}

/** The uses with `value` first, the latest first. */
export function used(history: readonly string[], value: string): string[] {
  return [value, ...history.filter((h) => h !== value)].slice(0, HISTORY_MAX);
}

/** The favourites with `value` starred (last, in the order they were starred) or not. */
export function starred(favorites: readonly string[], value: string, on: boolean): string[] {
  const rest = favorites.filter((f) => f !== value);
  return on ? [...rest, value].slice(-FAVORITES_MAX) : rest;
}

/** Whether the lists have the row `value` names: a branch deleted or a worktree gone has none. */
export function present(value: string, b: BranchesOk, trees: WorktreesOk | null): boolean {
  const picked = parseValue(value);
  if (picked?.kind === "local") return b.local.some((l) => l.name === picked.name);
  if (picked?.kind === "remote") return b.remote.some((r) => r.ref === picked.name);
  const slug = parseWorktreeValue(value);
  return typeof slug === "string" && trees !== null && trees.worktrees.some((r) => r.slug === slug && !r.gone);
}

/** The favourites the lists have, in the order they were starred. */
export function favoriteValues(favorites: readonly string[], b: BranchesOk, trees: WorktreesOk | null): string[] {
  return favorites.filter((f) => present(f, b, trees));
}

const time = (iso: string): number => {
  const t = Date.parse(iso);
  return Number.isFinite(t) ? t : 0;
};

/**
 * The recent rows: the current branch, then the ones last used from the dropdown, latest first;
 * while fewer than {@link RECENT_SHOWN}, the local branches last committed to (none held by
 * another worktree). Never a favourite, never twice, never one the lists lack.
 */
export function recentValues(history: readonly string[], favorites: readonly string[], b: BranchesOk, trees: WorktreesOk | null): string[] {
  const current = b.branch !== null && !b.detached ? [localValue(b.branch)] : [];
  const seeds = b.local.filter((l) => l.worktree === null).sort((x, y) => time(y.date) - time(x.date)).map((l) => localValue(l.name));
  const out: string[] = [];
  for (const v of [...current, ...history, ...seeds]) {
    if (out.length >= RECENT_SHOWN) break;
    if (out.includes(v) || favorites.includes(v) || !present(v, b, trees)) continue;
    out.push(v);
  }
  return out;
}

/** The favourites and uses of this workspace, read once and written on each change. */
export class Picks {
  favorites: string[] = [];
  history: string[] = [];

  /** Reads what was kept; a change made meanwhile stays first. */
  async load(): Promise<void> {
    try {
      const kept = await viewState.getAll([FAVORITES_KEY, HISTORY_KEY]);
      const favorites = valueList(kept[FAVORITES_KEY], FAVORITES_MAX);
      this.favorites = valueList([...favorites, ...this.favorites], FAVORITES_MAX);
      this.history = valueList([...this.history, ...valueList(kept[HISTORY_KEY], HISTORY_MAX)], HISTORY_MAX);
    } catch (e) {
      // Without a store (no workspace) the lists live as long as the view.
      console.warn("git: favourite branches not read", e);
    }
  }

  isFavorite(value: string): boolean {
    return this.favorites.includes(value);
  }

  star(value: string, on: boolean): void {
    this.favorites = starred(this.favorites, value, on);
    this.save(FAVORITES_KEY, this.favorites);
  }

  use(value: string): void {
    this.history = used(this.history, value);
    this.save(HISTORY_KEY, this.history);
  }

  private save(key: string, list: string[]): void {
    viewState.set(key, list).catch((e: unknown) => { console.warn("git: a branch list was not kept:", key, e); });
  }
}

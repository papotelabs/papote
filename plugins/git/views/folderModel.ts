// The folder selector's logic, without the view (folderView.ts draws it): the chip beside the
// branch selector that says which folder the Git views look at, the main checkout or a
// conversation's worktree (`.papote/work/<slug>`), and the rows of its dropdown. Which folder is
// looked at and which branch it is on are two questions, so they are two controls: this one never
// switches a branch, the branch selector never changes folder.

import type { ChoiceOption, ListboxGroup, Tone } from "@papote/plugin/view";
import type { BranchesOk } from "../shared/branches.ts";
import type { WorktreeRow, WorktreesOk } from "../shared/worktrees.ts";
import { FAVORITES_GROUP, countWords, withStar } from "./branchSections.ts";
import type { Words } from "./strings.ts";
import { MAIN_ICON, MAIN_VALUE, WORKTREE_GROUP, WORKTREE_ICON, mainOption, matchingWorktrees, worktreeName, worktreeOption, worktreeValue } from "./worktreeModel.ts";

/** The folder chip's widest, in rem: a slug is cut there (its tooltip says it whole). */
export const FOLDER_REM = 12;
/** From this many worktrees on, the dropdown has a filter. */
export const FILTER_FROM = 8;

/** What the folder chip shows. */
export interface FolderFace {
  icon: string;
  tone: Tone;
  /** `Main checkout`, or the worktree's slug. */
  name: string;
  /** Its tooltip, which is also its description for assistive software. */
  tooltip: string;
}

/**
 * The chip's face: the main checkout plain, a worktree in the accent with its slug (the Git tab's
 * banner is in the same accent). `row`: the worktree's row once read; `branch`: what the folder
 * has checked out, when the row does not say.
 */
export function folderFace(w: Words, slug: string | null, row: WorktreeRow | null, branch: string | null): FolderFace {
  if (slug === null) return { icon: MAIN_ICON, tone: "neutral", name: w.t("wt.main"), tooltip: w.t("fd.tip.main") };
  const facts = { folder: row?.path ?? `.papote/work/${slug}`, title: row ? worktreeName(row) : slug };
  const on = row?.branch ?? branch;
  const what = on === null ? w.t("wt.tipPlain", facts) : w.t("wt.tip", { ...facts, branch: on });
  return { icon: WORKTREE_ICON, tone: "primary", name: slug, tooltip: `${what}. ${w.t("fd.tip.back")}` };
}

/**
 * Whether the repository has a conversation's worktree, as the branch list tells: a branch one of
 * them has checked out. Read from the branches because the list of worktrees itself is slow (git
 * status in each) and is read only for the open dropdown. Without one the folder chip is hidden:
 * there is one folder, nothing to choose.
 */
export function hasWorktrees(b: BranchesOk | null): boolean {
  return b !== null && b.local.some((l) => l.worktree?.papote === true);
}

/** What the dropdown's rows are drawn from. */
export interface FolderState {
  /** The whole list, or null before it is read (or when the backend cannot list them). */
  list: WorktreesOk | null;
  /** The worktree looked at, or null for the main checkout; `row`: its row, read apart for the chip. */
  viewed: string | null;
  row: WorktreeRow | null;
  favorites: readonly string[];
  filter: string;
}

/** The dropdown's listbox: its value, rows and headings, and what to say when the filter matches none. */
export interface FolderList {
  value: string;
  options: ChoiceOption[];
  groups: ListboxGroup[];
  empty: string | null;
}

/** The row of the worktree looked at before the list is read: what its slug alone says. */
function bareRow(slug: string): WorktreeRow {
  return { slug, path: `.papote/work/${slug}`, conversation: null, title: null, branch: null, ahead: null, changed: null, gone: false };
}

/**
 * The rows: the main checkout first, always (the way back), then the starred worktrees, then the
 * others, those matching the filter. Before the list is read, the main checkout and the worktree
 * looked at, so the dropdown is never empty while git answers. A conversation's worktree still
 * there carries a star.
 */
export function folderList(w: Words, s: FolderState): FolderList {
  let rows: WorktreeRow[] = [];
  if (s.list !== null) rows = matchingWorktrees(s.list, s.filter);
  else if (s.viewed !== null) rows = [s.row ?? bareRow(s.viewed)];
  const options = rows.map((row) => {
    const option = worktreeOption(w, row);
    return row.slug !== null && !row.gone ? withStar(w, option, s.favorites) : option;
  });
  const starred = options.filter((o) => o.toggle?.pressed === true).map((o) => ({ ...o, group: FAVORITES_GROUP }));
  const others = options.filter((o) => o.toggle?.pressed !== true);
  const total = s.list?.total ?? rows.length;
  const groups: ListboxGroup[] = [
    { key: FAVORITES_GROUP, label: w.t("br.favorites"), trailing: String(starred.length) },
    { key: WORKTREE_GROUP, label: w.t("wt.section"), trailing: countWords(w, s.list?.worktrees.length ?? rows.length, total) },
  ];
  const empty = s.filter.trim() !== "" && rows.length === 0 ? w.t("fd.noMatch", { filter: s.filter }) : null;
  return { value: s.viewed === null ? MAIN_VALUE : worktreeValue(s.viewed), options: [mainOption(w, s.list), ...starred, ...others], groups, empty };
}

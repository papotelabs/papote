// The worktrees' rows and the branch chip's face in one, without the view (wiki: Git plugin ›
// Worktrees › The worktree selector; mockups git-worktrees pages 2 and 3): the rows of the folder
// selector's list (folderModel.ts builds it) and the branch chip while a conversation's worktree
// is looked at, locked. Titles, slugs and branches are data, shown as they are.
//
// Not drawn: the mockup's "● working" beside a conversation that is running. No handler gives a
// plugin a conversation's state, so the row cannot know it.

import type { ChoiceOption } from "@papote/plugin/view";
import type { WorktreeRow, WorktreesOk } from "../shared/worktrees.ts";
import { countsOf, matches, type ChipFace } from "./branchModel.ts";
import type { Words } from "./strings.ts";

/** The icon of a worktree: its rows and the folder chip while one is looked at, as the mockup draws them. */
export const WORKTREE_ICON = "folder-git-2";
/** The icon of the main checkout, in the folder chip and its row. */
export const MAIN_ICON = "folder";
/** The icon of a branch that cannot be switched from here: the chip in a worktree, a branch another worktree holds. */
export const LOCK_ICON = "lock";
/** The listbox group of the worktrees no star pins. */
export const WORKTREE_GROUP = "worktrees";
/** The value of the main checkout's row. */
export const MAIN_VALUE = "main";

export const worktreeValue = (slug: string): string => `wt:${slug}`;

/** What a value of the folder listbox stands for: a slug, `null` for the main checkout, or undefined for none of its values. */
export function parseWorktreeValue(value: string): string | null | undefined {
  if (value === MAIN_VALUE) return null;
  return value.startsWith("wt:") && value.length > 3 ? value.slice(3) : undefined;
}

/** A worktree's name: its conversation's title, else its slug, else its folder. */
export function worktreeName(row: WorktreeRow): string {
  return row.title ?? row.slug ?? row.path;
}

/** The row of the worktree `slug`, when the list has it. */
export function rowOf(list: WorktreesOk | null, slug: string | null): WorktreeRow | null {
  if (list === null || slug === null) return null;
  return list.worktrees.find((r) => r.slug === slug) ?? null;
}

/** The main checkout's row: its branch and counts once the list says them (`list` null: before it is read). */
export function mainOption(w: Words, list: WorktreesOk | null): ChoiceOption {
  const option: ChoiceOption = { value: MAIN_VALUE, label: w.t("wt.main"), icon: MAIN_ICON, detail: w.t("wt.mainPlain") };
  if (list === null) return option;
  const main = list.main;
  option.detail = w.t("wt.mainDetail", { branch: main.detached ? (main.head ?? "HEAD") : (main.branch ?? "HEAD") });
  const counts = countsOf(w, main.ahead, main.behind);
  if (counts) option.trailing = counts;
  return option;
}

/** A worktree's row: its conversation's title, its branch, and whether it changed. */
export function worktreeOption(w: Words, row: WorktreeRow): ChoiceOption {
  const value = row.slug === null ? `path:${row.path}` : worktreeValue(row.slug);
  const option: ChoiceOption = { value, label: worktreeName(row), group: WORKTREE_GROUP, icon: WORKTREE_ICON };
  const ahead = row.ahead ? ` ${w.t("br.ahead", { count: row.ahead })}` : "";
  option.detail = row.slug === null ? w.t("wt.notPapote") : `${row.branch ?? row.path}${ahead}`;
  if (row.gone) {
    option.trailing = w.t("wt.gone");
    option.disabled = true;
  } else if (row.changed !== null) {
    if (row.changed > 0) {
      option.badge = w.t("wt.changed", { count: row.changed });
      option.badgeTone = "warning";
    } else {
      option.trailing = w.t("wt.clean");
    }
  }
  // A worktree that is not Papote's has no slug: the address cannot name it.
  if (row.slug === null) option.disabled = true;
  return option;
}

/** The worktrees whose title, branch or folder match the filter. */
export function matchingWorktrees(list: WorktreesOk, filter: string): WorktreeRow[] {
  return list.worktrees.filter((r) => matches(filter, [worktreeName(r), r.branch ?? "", r.path].join(" ")));
}

/**
 * The branch chip while a conversation's worktree is looked at: a lock for its icon (the branch
 * is the conversation's, and cannot be switched here), the worktree's branch, and the commits
 * ahead of its base; its tooltip, which is also its description for assistive software, says why
 * it is locked. Which folder this is, the folder chip beside it says. Before the list has the
 * worktree's row, the branch the folder has checked out (`face`).
 */
export function lockedFace(w: Words, face: ChipFace, row: WorktreeRow | null): ChipFace {
  const branch = row?.branch ?? face.name;
  const ahead = row?.ahead ? w.t("br.ahead", { count: row.ahead }) : null;
  return {
    ...face,
    icon: face.op ? face.icon : LOCK_ICON,
    name: branch,
    counts: face.op ? null : ahead,
    dashed: false,
    tooltip: [branch, w.t("br.locked.tip"), ...(face.op ? [face.op] : [])].join(" · "),
  };
}

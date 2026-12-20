// The worktree selector's logic, without the view (wiki: Git plugin › Worktrees › The worktree
// selector; mockups git-worktrees pages 2 and 3): the rows of the dropdown's Worktrees section and
// the chip's face while a conversation's worktree is looked at. Titles, slugs and branches are
// data, shown as they are.
//
// Not drawn: the mockup's "● working" beside a conversation that is running. No handler gives a
// plugin a conversation's state, so the row cannot know it.

import type { ChoiceOption } from "@papote/plugin/view";
import type { WorktreeRow, WorktreesOk } from "../shared/worktrees.ts";
import { countsOf, matches, type ChipFace } from "./branchModel.ts";
import type { Words } from "./strings.ts";

/** The icon of a worktree: its rows and the chip while one is looked at, as the mockup draws them. */
export const WORKTREE_ICON = "folder-git-2";
/** The listbox group of the Worktrees section. */
export const WORKTREE_GROUP = "worktrees";
/** The value of the main checkout's row. */
export const MAIN_VALUE = "main";

export const worktreeValue = (slug: string): string => `wt:${slug}`;

/** What a value of the Worktrees listbox stands for: a slug, `null` for the main checkout, or undefined for none of its values. */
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

function mainOption(w: Words, list: WorktreesOk): ChoiceOption {
  const main = list.main;
  const branch = main.detached ? (main.head ?? "HEAD") : (main.branch ?? "HEAD");
  const option: ChoiceOption = { value: MAIN_VALUE, label: w.t("wt.main"), group: WORKTREE_GROUP, icon: "git-branch", detail: w.t("wt.mainDetail", { branch }) };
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

/** The Worktrees section's rows: the main checkout, then each worktree whose words match the filter. */
export function worktreeOptions(w: Words, list: WorktreesOk, filter: string): ChoiceOption[] {
  return [mainOption(w, list), ...matchingWorktrees(list, filter).map((r) => worktreeOption(w, r))];
}

/** The worktrees whose title, branch or folder match the filter. */
export function matchingWorktrees(list: WorktreesOk, filter: string): WorktreeRow[] {
  return list.worktrees.filter((r) => matches(filter, [worktreeName(r), r.branch ?? "", r.path].join(" ")));
}

/** The section's heading: its note, or how many of how many are listed. */
export function worktreeTrailing(w: Words, list: WorktreesOk): string {
  return list.worktrees.length < list.total ? w.t("wt.shown", { shown: list.worktrees.length, total: list.total }) : w.t("wt.sectionNote");
}

/**
 * The chip while the worktree `slug` is looked at: accent, the worktree icon, its branch, and the
 * commits ahead of its base; its conversation's title and folder in the tooltip. The title is not
 * in the label: `papote/<slug>` and the title are mostly the same words, so the two together
 * doubled the label and the chip cut the branch at a third and squeezed the counts. Before the
 * list has it, the branch the folder has checked out (`face`) and the slug.
 */
export function worktreeFace(w: Words, face: ChipFace, slug: string, row: WorktreeRow | null): ChipFace {
  const branch = row?.branch ?? face.name;
  const title = row ? worktreeName(row) : slug;
  const folder = row?.path ?? `.papote/work/${slug}`;
  const ahead = row?.ahead ? w.t("br.ahead", { count: row.ahead }) : null;
  return {
    ...face,
    icon: face.op ? face.icon : WORKTREE_ICON,
    tone: face.op ? face.tone : "primary",
    name: branch,
    counts: face.op ? null : ahead,
    dashed: false,
    tooltip: [w.t("wt.tip", { folder, title, branch }), ...(face.op ? [face.op] : [])].join(" · "),
  };
}

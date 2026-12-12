// The right-click menu of the Changes tree (wiki: Remote rendering, Menus, keys and focus), drawn
// by the pane as a `ui-menu` at the point of the tree's `contextmenu`: the view's own, not a
// `shell.menu` place, because its entries are greyed by each file's state and act on the whole
// selection. It offers what the pane's and the tab's buttons do: Open diff (what Enter opens: a
// conflicted file's resolver), Open in editor, Blame, Stage and Unstage, for one file, for the
// selection or for the files beneath a group or a folder; an entry that does not apply is greyed,
// not hidden, and Stage and Unstage say how many files they act on when there are several. Off
// the rows the list has its own menu: Select all, Stage all changes, Unstage all, Refresh.
//
// Not offered, because nothing answers them yet: Discard changes (the backend has no handler:
// "Discard comes later") and Copy path (a `ui-menu-item` cannot write the clipboard: the shell
// copies only on a press of a `ui-copy-button`).

import { el, type ElementNode } from "@papote/plugin/view";
import { fileKey, type TreeRow } from "./changeTree.ts";
import type { Words } from "./strings.ts";

/** Which of some rows each action applies to. */
export interface Plan {
  /** The file changes the rows hold: a file's own, a group's or a folder's every file, each once. */
  count: number;
  /** Stage and Unstage say their count: several rows, or a group or a folder. */
  many: boolean;
  /** The one file, when the rows are one file's row: Open diff, Open in editor, Blame. */
  one: TreeRow | null;
  /** The paths Stage applies to: not staged or untracked; a conflict only as the one file. */
  stage: string[];
  /** The paths Unstage applies to: staged. */
  unstage: string[];
}

/**
 * Which of `targets` Stage and Unstage apply to, as the rows' buttons decide it: a file under
 * Staged is unstaged, one under Changes or Untracked is staged. Staging a conflicted file marks it
 * resolved, so it is staged only alone, never among several nor through its folder or its group.
 */
export function planOf(targets: readonly TreeRow[]): Plan {
  const seen = new Set<string>();
  const stage = new Set<string>();
  const unstage = new Set<string>();
  const [first] = targets;
  const one = targets.length === 1 && first?.kind === "file" ? first : null;
  for (const row of targets) {
    for (const path of row.paths) {
      seen.add(fileKey(row.side, path));
      if (row.side === "staged") unstage.add(path);
      else if (row.side !== "conflict" || row === one) stage.add(path);
    }
  }
  return { count: seen.size, many: one === null, one, stage: [...stage], unstage: [...unstage] };
}

/** The words of Stage and Unstage for `plan`: the count they act on when it says it. */
export function bulkLabels(plan: Plan, w: Words): { stage: string; unstage: string } {
  return {
    stage: plan.many && plan.stage.length > 0 ? w.plural("menu.stageMany", plan.stage.length) : w.t("menu.stage"),
    unstage: plan.many && plan.unstage.length > 0 ? w.plural("menu.unstageMany", plan.unstage.length) : w.t("menu.unstage"),
  };
}

/** Whether the change leaves a file to open in the editor or to blame: a deletion does not. */
function onDisk(row: TreeRow): boolean {
  return row.change?.letter !== "D";
}

/** The one file's path, when its change leaves a file there. */
function pathOnDisk(one: TreeRow | null): string | null {
  const path = one?.paths[0];
  return one !== null && path !== undefined && onDisk(one) ? path : null;
}

/** `act` when `allowed`, else null (a greyed entry). */
function when(allowed: boolean, act: () => void): (() => void) | null {
  return allowed ? act : null;
}

export interface MenuActions {
  /** Opens the file's diff, as Enter does. */
  open(row: TreeRow): void;
  editor(path: string): void;
  blame(path: string): void;
  stage(paths: string[]): void;
  unstage(paths: string[]): void;
  close(): void;
}

export interface ListActions {
  selectAll(): void;
  stageAll(): void;
  unstageAll(): void;
  refresh(): void;
  close(): void;
}

/** A menu at `at`; choosing an entry closes it, then acts. */
function menuOf(label: string, at: { x: number; y: number }, close: () => void) {
  /** An entry; `act` null greys it. */
  const item = (text: string, icon: string, act: (() => void) | null, keys?: string): ElementNode =>
    el("ui-menu-item", { label: text, icon, disabled: act === null, ...(keys === undefined ? {} : { keys }) }, [], {
      select: () => {
        close();
        act?.();
      },
    });
  const menu = (items: ElementNode[]): ElementNode => el("ui-menu", { open: true, at, label }, items, { close });
  return { item, menu };
}

/**
 * The menu of `targets` (at least one row) at `at`: one file's, the selection's, or a group's or a
 * folder's. `busy`: a write is running, so Stage and Unstage wait, as the rows' buttons do.
 */
export function fileMenu(targets: readonly TreeRow[], at: { x: number; y: number }, busy: boolean, a: MenuActions, w: Words): ElementNode {
  const plan = planOf(targets);
  const { one } = plan;
  const words = bulkLabels(plan, w);
  const [first] = targets;
  const label = targets.length === 1 && first ? w.t("menu.of", { name: first.label }) : w.plural("menu.ofMany", plan.count);
  const { item, menu } = menuOf(label, at, a.close);
  const there = pathOnDisk(one);
  const canBlame = one?.side !== "untracked";
  return menu([
    item(one?.side === "conflict" ? w.t("resolve") : w.t("menu.open"), "file-code", when(one !== null, () => a.open(one as TreeRow)), w.t("menu.enterKey")),
    item(w.t("openInEditor"), "file-pen", when(there !== null, () => a.editor(there as string))),
    item(w.t("blame"), "clock", when(there !== null && canBlame, () => a.blame(there as string))),
    el("ui-divider", {}),
    item(words.stage, "plus", when(!busy && plan.stage.length > 0, () => a.stage(plan.stage))),
    item(words.unstage, "minus", when(!busy && plan.unstage.length > 0, () => a.unstage(plan.unstage))),
  ]);
}

/** What the list's own menu can do now. */
export interface ListState {
  /** There are file rows to select. */
  files: boolean;
  /** There is something to stage, and to unstage, and no write is running. */
  stage: boolean;
  unstage: boolean;
}

/** The list's own menu, off the rows. */
export function listMenu(at: { x: number; y: number }, s: ListState, a: ListActions, w: Words): ElementNode {
  const { item, menu } = menuOf(w.t("treeLabel"), at, a.close);
  return menu([
    item(w.t("menu.selectAll"), "square-check", s.files ? () => a.selectAll() : null),
    el("ui-divider", {}),
    item(w.t("menu.stageAll"), "plus", s.stage ? () => a.stageAll() : null),
    item(w.t("menu.unstageAll"), "minus", s.unstage ? () => a.unstageAll() : null),
    el("ui-divider", {}),
    item(w.t("refresh"), "refresh-cw", () => a.refresh()),
  ]);
}

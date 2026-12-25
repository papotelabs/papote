// The right-click menu of the scenario list, drawn by this view as a `ui-menu` at the point of the
// list's `contextmenu` (like the Runner's script menu): its entries act on the whole selection, and
// go through the tab's own calls (one conversation for several runs, Delete's confirmation). Run
// and Delete take the count when several are selected; Edit is for one scenario, greyed otherwise.

import { el, type ElementNode } from "@papote/plugin/view";
import type { ScenarioRow } from "../shared/types.ts";
import type { Strings } from "./strings.ts";

/** What the menu's entries do; each acts on the targets the menu was opened for. */
export interface MenuActions {
  run(scenarios: readonly ScenarioRow[]): void;
  edit(scenario: ScenarioRow): void;
  move(scenarios: readonly ScenarioRow[]): void;
  askDelete(scenarios: readonly ScenarioRow[]): void;
  close(): void;
}

/** What a folder menu's entries do, on the folder `path` ("" is the top level, below the rows). */
export interface FolderActions {
  newHere(path: string): void;
  newFolder(path: string): void;
  rename(path: string): void;
  remove(path: string): void;
  close(): void;
}

/** One entry: choosing it closes the menu, then acts; `act` null greys it. */
function entry(a: { close(): void }, label: string, icon: string, act: (() => void) | null, danger = false): ElementNode {
  return el("ui-menu-item", { label, icon, disabled: act === null, ...(danger ? { danger: true } : {}) }, [], {
    select: () => {
      a.close();
      act?.();
    },
  });
}

/** The menu of folder `path` at `at`: New scenario here, New sub-folder, Rename and Delete (greyed unless `empty`); the top level has the first two. */
export function folderMenu(path: string, empty: boolean, at: { x: number; y: number }, a: FolderActions, s: Strings): ElementNode {
  const root = path === "";
  const lastName = path.slice(path.lastIndexOf("/") + 1);
  return el("ui-menu", { open: true, at, label: root ? s.t("title") : s.t("folderMenuOf", { name: lastName }) }, [
    entry(a, s.t("menuNewHere"), "plus", () => a.newHere(path)),
    entry(a, root ? s.t("menuNewTopFolder") : s.t("menuNewFolder"), "folder-plus", () => a.newFolder(path)),
    ...(root ? [] : [
      el("ui-divider", {}),
      entry(a, s.t("menuRenameFolder"), "pencil", () => a.rename(path)),
      entry(a, s.t("menuDeleteFolder"), "trash-2", empty ? () => a.remove(path) : null, true),
    ]),
  ], { close: () => a.close() });
}

/** The menu of `targets` (one scenario, or the selection) at `at`. Choosing an entry closes the menu, then acts. */
export function scenarioMenu(targets: readonly ScenarioRow[], at: { x: number; y: number }, a: MenuActions, s: Strings): ElementNode {
  const many = targets.length > 1;
  const first = targets[0];
  const item = (label: string, icon: string, act: (() => void) | null, danger = false): ElementNode => entry(a, label, icon, act, danger);
  const label = many ? s.t("menuOfMany") : s.t("menuOf", { name: first?.name ?? "" });
  return el("ui-menu", { open: true, at, label }, [
    item(many ? s.plural("runMany", targets.length) : s.t("run"), "play", () => a.run(targets)),
    item(s.t("edit"), "pencil", !many && first ? () => a.edit(first) : null),
    item(s.t("menuMove"), "arrow-right-left", () => a.move(targets)),
    el("ui-divider", {}),
    item(many ? s.plural("deleteMany", targets.length) : s.t("delete"), "trash-2", () => a.askDelete(targets), true),
  ], { close: () => a.close() });
}

// What the tab asks the backend about folders and moves: each tells how it ended in a toast (a
// failure with the backend's words) and never throws. The backend's `changed` event redraws.

import { call, fail, reason, toast } from "@papote/plugin/view";
import type { ScenarioRow } from "../shared/types.ts";
import { TOAST } from "./failures.ts";
import type { Strings } from "./strings.ts";

/** Calls `method`; answers whether it worked, telling `path`'s failure when not. */
async function folderCall(s: Strings, method: string, args: Record<string, unknown>, path: string): Promise<boolean> {
  try {
    await call(method, args);
    return true;
  } catch (error) {
    fail(s.t("folderFailed", { path, reason: reason(error) }), { id: TOAST.folder });
    return false;
  }
}

/** Creates folder `path`. */
export async function createFolder(s: Strings, path: string): Promise<void> {
  if (await folderCall(s, "createScenarioDir", { dir: path }, path)) toast(s.t("folderCreated", { path }), { id: TOAST.folder });
}

/** Renames the last segment of folder `path` to `name`; the backend takes the whole new path. */
export async function renameFolder(s: Strings, path: string, name: string): Promise<void> {
  const to = `${path.slice(0, path.lastIndexOf("/") + 1)}${name}`;
  if (await folderCall(s, "renameScenarioDir", { dir: path, to }, path)) toast(s.t("folderRenamed", { name }), { id: TOAST.folder });
}

/** Deletes the empty folder `path`; the backend refuses a folder that holds something. */
export async function deleteFolder(s: Strings, path: string): Promise<void> {
  if (await folderCall(s, "deleteScenarioDir", { dir: path }, path)) toast(s.t("folderDeleted", { path }), { id: TOAST.folder });
}

/** Deletes `rows` one by one: each failure told, the others still go; the deleted told at the end. Answers those deleted. */
export async function deleteScenarios(s: Strings, rows: readonly ScenarioRow[]): Promise<ScenarioRow[]> {
  const removed: ScenarioRow[] = [];
  for (const scenario of rows) {
    try {
      await call("deleteScenario", { id: scenario.id });
      removed.push(scenario);
    } catch (error) {
      fail(s.t("deleteFailed", { name: scenario.name, reason: reason(error) }), { id: TOAST.delete });
    }
  }
  const first = removed[0];
  if (first) toast(removed.length === 1 ? s.t("deleted", { name: first.name }) : s.plural("deletedMany", removed.length), { id: TOAST.delete });
  return removed;
}

/** Moves `rows` to folder `dir` one by one (each failure told, the others still go); answers old id → new id for those moved. */
export async function moveScenarios(s: Strings, rows: readonly ScenarioRow[], dir: string): Promise<Map<string, string>> {
  const moved = new Map<string, string>();
  for (const row of rows) {
    try {
      const answer = await call<{ id?: unknown }>("moveScenario", { id: row.id, dir });
      moved.set(row.id, typeof answer?.id === "string" ? answer.id : row.id);
    } catch (error) {
      fail(s.t("moveFailed", { name: row.name, reason: reason(error) }), { id: TOAST.move });
    }
  }
  if (moved.size > 0) toast(s.plural("moved", moved.size), { id: TOAST.move });
  return moved;
}

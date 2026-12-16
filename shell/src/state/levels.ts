// The approval levels the person has (wiki: Permissions and approval levels › 4, 8), as the agent
// chip's Approval list and Settings › Agents' select offer them: Papote's four, as edited, then the
// person's own. Read with `settings.levels`; the settings pages that change a level read it again,
// and so does each `hello` once it was read (the latest answer wins: latest.ts). Until it has
// answered (or when it cannot), Papote's four stand by their built-in words. Which levels are built
// in, and the locked rows above every level's rules, are the server's (`builtIn`, `locked`).

import { createSignal, untrack } from "solid-js";
import { createStore } from "solid-js/store";
import type { LevelEntry } from "../api/levelWire";
import { connection, messageOf } from "./client";
import { latestAnswer } from "./latest";
import { APPROVAL, APPROVAL_MODES } from "./pame";

interface LevelsState {
  status: "idle" | "loading" | "ready" | "error";
  levels: LevelEntry[];
  error: string | null;
}

/** The levels as last read; `error` says why the last read failed. */
export const [levelsState, setLevelsState] = createStore<LevelsState>({ status: "idle", levels: [], error: null });

/** Each read, and each change a page made: an older answer never replaces a newer one. */
const levelsAnswer = latestAnswer();

/** A read of the levels, newer than any before it. */
async function readLevels(): Promise<void> {
  setLevelsState("status", "loading");
  await levelsAnswer.run(
    () => connection.request("settings.levels", {}),
    ({ levels }) => { setLevelsState({ status: "ready", levels, error: null }); },
    (err) => { setLevelsState({ status: "error", error: messageOf(err) }); },
  );
}

/** The read a page asked for, shared by the pages that open together. */
let asking: Promise<void> | null = null;

/** Reads the levels again; a failure keeps the ones held and says why in `levelsState.error`. */
export function loadLevels(): Promise<void> {
  asking ??= readLevels().finally(() => { asking = null; });
  return asking;
}

/** Read again on each `hello` once read: a level may have changed in another window meanwhile. */
connection.onReady(() => { if (untrack(() => levelsState.status) !== "idle") void readLevels(); });

/** The levels as `settings.levels` has just answered, read by a page that asked itself. */
export function levelsRead(levels: LevelEntry[]): void {
  levelsAnswer.supersede();
  setLevelsState({ status: "ready", levels, error: null });
}

/** A page changed the list: a read on its way is older, so it is dropped and asked again. */
function changedByPage(): void {
  levelsAnswer.supersede();
  if (levelsState.status === "loading") void readLevels();
}

/** A level a page has saved, reset or deleted. */
export interface LevelEdit {
  level: string;
}

/**
 * The last level a page saved, reset or deleted, a new object each time (so the same level twice is
 * two changes): what reads a level, such as a workspace's changes of it, reads it again.
 */
const [lastLevelEdit, setLastLevelEdit] = createSignal<LevelEdit | null>(null, { equals: false });
export { lastLevelEdit };

/** Puts a level, as a page has just saved it, in the list (a new one at the end). */
export function levelSaved(level: LevelEntry): void {
  const at = levelsState.levels.findIndex((l) => l.id === level.id);
  if (at >= 0) setLevelsState("levels", at, level);
  else setLevelsState("levels", [...levelsState.levels, level]);
  changedByPage();
  setLastLevelEdit({ level: level.id });
}

/** A level taken away (deleted) from the list. */
export function levelGone(id: string): void {
  setLevelsState("levels", levelsState.levels.filter((l) => l.id !== id));
  changedByPage();
  setLastLevelEdit({ level: id });
}

/** One level to choose from. */
export interface LevelChoice {
  id: string;
  name: string;
  description: string;
}

/** Every level to choose from: those read, else Papote's four by their built-in words. */
export function levelChoices(): LevelChoice[] {
  if (levelsState.levels.length > 0) return levelsState.levels.map((l) => ({ id: l.id, name: l.name, description: l.description }));
  return APPROVAL_MODES.map((id) => ({ id, name: APPROVAL[id]?.label ?? id, description: APPROVAL[id]?.line ?? "" }));
}

/** A level's name: as read, else Papote's built-in one, else its id (a level since deleted). */
export function levelName(id: string): string {
  return levelsState.levels.find((l) => l.id === id)?.name ?? APPROVAL[id]?.label ?? id;
}

/** What a level is for, in a line: as read, else the built-in one. */
export function levelLine(id: string): string {
  const read = levelsState.levels.find((l) => l.id === id)?.description;
  if (read !== undefined && read !== "") return read;
  return APPROVAL[id]?.line ?? "A level of your own: its rows are in Settings › Agents & models › Approval levels.";
}

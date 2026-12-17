// The approval levels of one workspace (wiki: Permissions and approval levels › 4, 8), as the agent
// chip's Approval list and Settings › Agents' select offer them: Papote's four, as edited there,
// then the person's own. Each workspace owns its levels; a conversation outside any workspace reads
// the template's. Read with `settings.levels` and the scope; the store holds one scope at a time,
// the last asked for, and reads again on each `hello` once read (the latest answer wins:
// latest.ts). Until it has answered (or when it cannot), Papote's four stand by their built-in
// words. Which levels are built in, and the locked rows above every level's rules, are the
// server's (`builtIn`, `locked`).

import { createSignal, untrack } from "solid-js";
import { createStore } from "solid-js/store";
import { levelScope, type LevelEntry } from "../api/levelWire";
import { connection, messageOf } from "./client";
import { latestAnswer } from "./latest";
import { APPROVAL, APPROVAL_MODES } from "./pame";

interface LevelsState {
  status: "idle" | "loading" | "ready" | "error";
  /** Whose levels: a workspace's slug, or null for the template. */
  workspace: string | null;
  levels: LevelEntry[];
  error: string | null;
}

/** The levels as last read; `error` says why the last read failed. */
export const [levelsState, setLevelsState] = createStore<LevelsState>({ status: "idle", workspace: null, levels: [], error: null });

/** Each read, and each change a page made: an older answer never replaces a newer one. */
const levelsAnswer = latestAnswer();

/** A read of `workspace`'s levels (null: the template's), newer than any before it. */
async function readLevels(workspace: string | null): Promise<void> {
  if (levelsState.workspace !== workspace) setLevelsState({ workspace, levels: [] });
  setLevelsState("status", "loading");
  await levelsAnswer.run(
    () => connection.request("settings.levels", { scope: levelScope(workspace) }),
    ({ levels }) => { setLevelsState({ status: "ready", workspace, levels, error: null }); },
    (err) => { setLevelsState({ status: "error", error: messageOf(err) }); },
  );
}

/** The read a page asked for, shared by the pages that open together on the same scope. */
let asking: { workspace: string | null; read: Promise<void> } | null = null;

/** Reads `workspace`'s levels again (null: the template's); a failure keeps the ones held and says why in `levelsState.error`. */
export function loadLevels(workspace: string | null): Promise<void> {
  if (asking !== null && asking.workspace === workspace) return asking.read;
  const read = readLevels(workspace).finally(() => { if (asking?.read === read) asking = null; });
  asking = { workspace, read };
  return read;
}

/**
 * The names of each workspace's levels (the template's under `""`), kept apart from the one scope
 * above: a list of conversations from several workspaces names each row's level in its own.
 */
const [namesByScope, setNamesByScope] = createStore<Record<string, Record<string, string>>>({});
const nameScopes = new Map<string, string | null>();
/** The scopes whose last read failed: asked again by the next list and by the next `hello`. */
const failedNameScopes = new Set<string>();
/** Per scope, bumped by each change a page made: a read begun before it is older and is dropped. */
const nameGeneration = new Map<string, number>();
const scopeKey = (workspace: string | null): string => workspace ?? "";

/** Reads `workspace`'s level names (null: the template's) once, and again on each `hello`; again at once when the last read failed. */
export function loadLevelNames(workspace: string | null): Promise<void> {
  const key = scopeKey(workspace);
  if (nameScopes.has(key) && !failedNameScopes.has(key)) return Promise.resolve();
  nameScopes.set(key, workspace);
  return readLevelNames(workspace);
}

async function readLevelNames(workspace: string | null): Promise<void> {
  const key = scopeKey(workspace);
  const generation = nameGeneration.get(key) ?? 0;
  try {
    const { levels } = await connection.request("settings.levels", { scope: levelScope(workspace) });
    if ((nameGeneration.get(key) ?? 0) !== generation) return;
    failedNameScopes.delete(key);
    setNamesByScope(key, Object.fromEntries(levels.map((l) => [l.id, l.name])));
  } catch {
    // Not read: the built-in names stand, and the next list or `hello` asks again.
    if ((nameGeneration.get(key) ?? 0) === generation) failedNameScopes.add(key);
  }
}

/** A page changed `workspace`'s levels: reads on their way are older and are dropped. */
function namesChanged(workspace: string | null): void {
  const key = scopeKey(workspace);
  nameGeneration.set(key, (nameGeneration.get(key) ?? 0) + 1);
}

/** A level's name in `workspace` (null: the template): as read there, else Papote's built-in one, else its id. */
export function levelNameIn(workspace: string | null, id: string): string {
  const names = namesByScope[scopeKey(workspace)];
  if (names !== undefined && Object.hasOwn(names, id)) return names[id] ?? id;
  return APPROVAL[id]?.label ?? id;
}

/** Read again on each `hello` once read: a level may have changed in another window meanwhile. */
connection.onReady(() => {
  untrack(() => {
    if (levelsState.status !== "idle") void readLevels(levelsState.workspace);
    for (const workspace of nameScopes.values()) void readLevelNames(workspace);
  });
});

/** A page changed the list: a read on its way is older, so it is dropped and asked again. */
function changedByPage(): void {
  levelsAnswer.supersede();
  if (levelsState.status === "loading") void readLevels(levelsState.workspace);
}

/** A level a page has saved, reset or deleted, and whose. */
export interface LevelEdit {
  workspace: string | null;
  level: string;
}

/**
 * The last level a page saved, reset or deleted, a new object each time (so the same level twice is
 * two changes): what reads a level reads it again.
 */
const [lastLevelEdit, setLastLevelEdit] = createSignal<LevelEdit | null>(null, { equals: false });
export { lastLevelEdit };

/** Puts a level of `workspace` (null: the template), as a page has just saved it, in the list held when it is that scope's. */
export function levelSaved(workspace: string | null, level: LevelEntry): void {
  const key = scopeKey(workspace);
  if (nameScopes.has(key)) {
    namesChanged(workspace);
    // The first read may still be on its way (no map yet): it was dropped, so ask again.
    if (namesByScope[key] === undefined) void readLevelNames(workspace);
    else setNamesByScope(key, (names) => ({ ...names, [level.id]: level.name }));
  }
  if (levelsState.workspace === workspace && levelsState.status !== "idle") {
    const at = levelsState.levels.findIndex((l) => l.id === level.id);
    if (at >= 0) setLevelsState("levels", at, level);
    else setLevelsState("levels", [...levelsState.levels, level]);
    changedByPage();
  }
  setLastLevelEdit({ workspace, level: level.id });
}

/** A level of `workspace` (null: the template) taken away (deleted). */
export function levelGone(workspace: string | null, id: string): void {
  if (nameScopes.has(scopeKey(workspace))) {
    namesChanged(workspace);
    void readLevelNames(workspace);
  }
  if (levelsState.workspace === workspace && levelsState.status !== "idle") {
    setLevelsState("levels", levelsState.levels.filter((l) => l.id !== id));
    changedByPage();
  }
  setLastLevelEdit({ workspace, level: id });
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

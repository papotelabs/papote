// Settings › This workspace › Approval levels, its state and calls (wiki: Permissions and approval
// levels › 4, 8): the level picked, the global level and what this workspace changes in it
// (levelRules.ts `overrideOf`), and the save of that change. Each answer is merged by item
// (`reconcile`), so the rows a save keeps keep their objects and their drawn rows.
//
// Only the level shown is ever saved or read back: another level, or another workspace, clears
// what was shown, and an answer for one that is no longer shown is dropped (a ticket).

import type { LevelEntry, LevelOverride, LevelView } from "../api/levelWire";
import { createStore, reconcile, unwrap } from "solid-js/store";
import { overrideIsEmpty, overrideOf } from "./levelRules";

export interface WorkspaceLevelsState {
  /** The level shown. */
  level: string;
  global: LevelEntry | null;
  change: LevelOverride | null;
  error: string | null;
  busy: boolean;
}

export interface WorkspaceLevelsDeps {
  /** The level as Papote has it, or as `workspace` sees it. */
  read: (level: string, workspace?: string) => Promise<LevelView>;
  saveOverride: (workspace: string, change: LevelOverride) => Promise<unknown>;
  revertOverride: (workspace: string, level: string) => Promise<unknown>;
  messageOf: (error: unknown) => string;
}

export interface WorkspaceLevelsPage {
  state: WorkspaceLevelsState;
  /** Shows `level` of `workspace`: what was shown of another is cleared first. */
  open: (level: string, workspace: string) => void;
  /** Saves what the workspace now changes in the level shown; nothing left reverts it. True once saved. */
  save: (next: LevelOverride) => Promise<boolean>;
}

export function createWorkspaceLevelsPage(initial: string, deps: WorkspaceLevelsDeps): WorkspaceLevelsPage {
  const [state, setState] = createStore<WorkspaceLevelsState>({ level: initial, global: null, change: null, error: null, busy: false });
  let shownIn = "";
  let asked = 0;

  const read = async (level: string, workspace: string): Promise<void> => {
    const mine = ++asked;
    try {
      const [base, here] = await Promise.all([deps.read(level), deps.read(level, workspace)]);
      if (mine !== asked) return;
      setState("global", reconcile(base.level, { key: "item" }));
      setState("change", reconcile(overrideOf(base.level, here.level), { key: "item" }));
      setState("error", null);
    } catch (error) {
      if (mine === asked) setState("error", deps.messageOf(error));
    }
  };

  const open = (level: string, workspace: string) => {
    if (level !== state.level || workspace !== shownIn) setState({ level, global: null, change: null, error: null });
    shownIn = workspace;
    void read(level, workspace);
  };

  const save = async (edited: LevelOverride): Promise<boolean> => {
    if (state.busy || edited.level !== state.level) return false;
    // Made of the shown change: sent as plain data, never as the store's live rows.
    const next = structuredClone(unwrap(edited));
    const workspace = shownIn;
    setState({ busy: true, error: null });
    try {
      if (overrideIsEmpty(next)) await deps.revertOverride(workspace, next.level);
      else await deps.saveOverride(workspace, next);
      if (state.level === next.level && shownIn === workspace) await read(next.level, workspace);
      return true;
    } catch (error) {
      setState("error", deps.messageOf(error));
      return false;
    } finally {
      setState("busy", false);
    }
  };

  return { state, open, save };
}

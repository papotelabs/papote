// The dev loop's restart, as the shell drives it (wiki: Backend design › The dev loop; Core tools
// and cards › `papote.request_restart`). Only the desktop app's `dev_loop_status` says the loop is
// active; in a browser, or when the command fails, it is not, and the app action's button stays
// disabled. A press asks first (the pre-flight, ui/frame/DevRestartHost.tsx) while turns are
// working; `dev_restart` makes the app exit, and the dev-loop script rebuilds and relaunches it.
// A refused restart keeps its message for the button, and Papote keeps running.
//
// Pure parts (the status read off the wire, the boot toast told once) are exported for tests;
// state/devLoopStart.ts wires them to the pre-flight and the toasts.

import type { DevLoopStatus } from "@bindings/DevLoopStatus";
import { createStore } from "solid-js/store";
import type { TauriBridge } from "./tauriBridge";

/** Where a restart is: none asked, the pre-flight deciding or open, waiting for turns, or exiting. */
export type RestartPhase = "idle" | "checking" | "waiting" | "restarting";

export interface DevLoopState {
  /** `dev_loop_status` answered `active: true`. */
  active: boolean;
  /** The failed rebuild's log, when this launch runs the previous build. */
  buildFailedLog: string | null;
  phase: RestartPhase;
  /** Why the last restart was refused; null when none was, or a new press cleared it. */
  error: string | null;
  /**
   * The card whose button started this restart: only that card tells the phase and the refusal.
   * Null when none did (a press nothing names).
   */
  origin: string | null;
}

/** What the note under the button of card `origin` shows: the phase and the refusal, on that card only. */
export function restartNoteOf(state: Pick<DevLoopState, "phase" | "error" | "origin">, origin: string | null): { phase: "waiting" | "restarting" | null; error: string | null } {
  if (origin === null || state.origin !== origin) return { phase: null, error: null };
  const phase = state.phase === "waiting" || state.phase === "restarting" ? state.phase : null;
  return { phase, error: state.error };
}

/** Why Rebuild and restart cannot be pressed now: not in the dev loop (a browser), or already exiting. */
export type RestartBlock = "inactive" | "restarting";

/** What stops a Rebuild and restart press, wherever its button is (a card, the bell, the DEV pill's menu); null when nothing does. */
export function restartBlock(state: Pick<DevLoopState, "active" | "phase">): RestartBlock | null {
  if (!state.active) return "inactive";
  return state.phase === "restarting" ? "restarting" : null;
}

/** `dev_loop_status`'s answer, read defensively: anything malformed counts as not in the loop. */
export function devLoopStatusOf(value: unknown): DevLoopStatus {
  if (typeof value !== "object" || value === null) return { active: false };
  const { active, buildFailedLog, firstError } = value as Record<string, unknown>;
  if (active !== true) return { active: false };
  // The log and its first error are kept only while the loop is active (the app does the same).
  if (typeof buildFailedLog !== "string" || buildFailedLog.trim() === "") return { active };
  return typeof firstError === "string" && firstError.trim() !== "" ? { active, buildFailedLog, firstError } : { active, buildFailedLog };
}

/** A command's rejection in words: Tauri rejects with the command's string. */
export function rejectionText(err: unknown): string {
  if (typeof err === "string" && err.trim() !== "") return err;
  if (err instanceof Error && err.message !== "") return err.message;
  return "the app gave no reason.";
}

/**
 * Tells the failed rebuild once per launch: `tell` runs for the first status with a log, never
 * again for the same log in this tab's session (a reload of the window keeps it; the next launch
 * starts a new session). `seen`/`mark` read and write that memory.
 */
export function createBuildFailedNotice(tell: (log: string, firstError: string | undefined) => void, seen: (log: string) => boolean, mark: (log: string) => void) {
  let told = false;
  return (status: DevLoopStatus): boolean => {
    const log = status.buildFailedLog;
    if (told || log === undefined || seen(log)) return false;
    told = true;
    mark(log);
    tell(log, status.firstError);
    return true;
  };
}

/** The failed-rebuild toast's detail: the log's first error, else the log's path. */
export function buildFailedDetail(log: string, firstError: string | undefined, pathText: (path: string) => string): string {
  return firstError !== undefined && firstError.trim() !== "" ? firstError : pathText(log);
}

/** The controller; `bridge` is null outside the desktop app. */
export function createDevLoop(bridge: (() => Promise<TauriBridge>) | null) {
  const [state, set] = createStore<DevLoopState>({ active: false, buildFailedLog: null, phase: "idle", error: null, origin: null });
  let loaded: Promise<DevLoopStatus> | null = null;

  return {
    state,
    /** Asks the app once; later calls answer the same status. */
    load(): Promise<DevLoopStatus> {
      loaded ??= (async () => {
        if (bridge === null) return { active: false };
        try {
          const status = devLoopStatusOf(await (await bridge()).invoke<unknown>("dev_loop_status"));
          set({ active: status.active, buildFailedLog: status.buildFailedLog ?? null });
          return status;
        } catch {
          // An app without the command (a release build refuses nothing, but an older one has none).
          return { active: false };
        }
      })();
      return loaded;
    },
    /**
     * The button of card `origin` was pressed: the pre-flight decides (or a press while waiting
     * reopens it). That card alone then shows where the restart is, and its refusal.
     */
    request(origin: string | null = null): void {
      if (!state.active || state.phase === "restarting") return;
      set({ phase: "checking", error: null, origin });
    },
    /** "Restart when they finish". */
    waitForClear(): void {
      if (state.phase === "checking") set("phase", "waiting");
    },
    /** Cancel: no restart asked any more, a wait included. */
    cancel(): void {
      if (state.phase !== "restarting") set("phase", "idle");
    },
    /** "Restart now", or no turn working: the app exits when it accepts. */
    async restartNow(): Promise<void> {
      if (bridge === null || state.phase === "restarting") return;
      set({ phase: "restarting", error: null });
      try {
        await (await bridge()).invoke<null>("dev_restart");
      } catch (err) {
        set({ phase: "idle", error: rejectionText(err) });
      }
    },
  };
}

export type DevLoop = ReturnType<typeof createDevLoop>;

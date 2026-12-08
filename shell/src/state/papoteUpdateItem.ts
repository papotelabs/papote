// Papote's own update as an item of Update all (wiki: Updates and distribution › Updates and the
// policy, "Papote itself", and Papote updates): when it is listed, and where its step stands while
// it runs. Pure, so tested without Tauri; state/papoteUpdateStep.ts wires it to the update store
// (state/updateClient.ts), which stays the one client of the app's `update_*` commands.

import type { UpdateStatus } from "@bindings/UpdateStatus";
import { updateView } from "./updates";

/** Papote's update, from the version running to the one offered. */
export interface PapoteUpdate {
  from: string;
  to: string;
}

/**
 * Papote's update when Update all may take it: inside the desktop app, with the `updates` flag on,
 * and an update the app can download or install (available, downloading, ready). A build that
 * cannot update itself reports `not-configured`, so it has none.
 */
export function papoteUpdateOf(desktop: boolean, flagOn: boolean, status: UpdateStatus | null): PapoteUpdate | null {
  if (!desktop || !flagOn || status === null) return null;
  const s = status.state;
  if (s.kind === "available" || s.kind === "downloading" || s.kind === "ready") return { from: status.version, to: s.version };
  return null;
}

/**
 * How Papote's step of Update all ended, short of the restart: `failed` with the error Settings ›
 * General shows; `waiting`, downloaded, its install held until no turn is working; `dropped`, the
 * download or the wait was ended elsewhere (Cancel on General).
 */
export type PapoteOutcome = { kind: "failed"; message: string } | { kind: "waiting" } | { kind: "dropped" };

/** What the step reads of the update store (state/updateClient.ts's `UpdatesState`). */
export interface PapoteRunState {
  status: UpdateStatus | null;
  command: string | null;
  actionError: string | null;
  installWhenClear: boolean;
  installAfterDownload: boolean;
}

/**
 * Where the step stands once it has asked for the download and the install (`updates.updateNow`):
 * null while it goes on (downloading, the wait for the pre-flight's answer, the install starting,
 * which closes Papote), else how it ended. `turnsRunning`: the pre-flight found a working turn, or
 * a workspace it could not read, so the install waits.
 */
export function papoteOutcome(s: PapoteRunState, turnsRunning: boolean): PapoteOutcome | null {
  // A refused command: the card's line under its buttons. Read once the command has ended.
  if (s.command === null && s.actionError !== null) return { kind: "failed", message: s.actionError };
  const status = s.status;
  if (status !== null && (status.state.kind === "error" || status.state.kind === "not-configured")) {
    const view = updateView(status, 0);
    return { kind: "failed", message: view.kind === "error" || view.kind === "not-configured" ? view.message : "" };
  }
  if (s.command !== null || s.installAfterDownload) return null;
  const kind = status?.state.kind;
  if (kind === "downloading") return null;
  if (kind === "ready" && s.installWhenClear) return turnsRunning ? { kind: "waiting" } : null;
  return { kind: "dropped" };
}

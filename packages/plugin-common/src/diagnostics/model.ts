// What the Diagnostics panel draws, apart from drawing it: the backend's answer read as untrusted
// (`diagnosticsPanel`, `startServer` and the event `diagnostics.changed` carry the same shape), the
// look of the server's state, and the address that opens a problem in the Files tab. Shared by the
// Rust and the TypeScript plugins.

import { workspaceLink, type StatusState } from "@papote/plugin/view";
import type { Key } from "./strings.ts";

/** The server's state, as the backend names it. */
export type ServerState = "busy" | "running" | "notRunning" | "missing" | "failed";

const STATES: readonly ServerState[] = ["busy", "running", "notRunning", "missing", "failed"];

/** An error or a warning: its file relative to the workspace, its line from 1. */
export interface Problem {
  path: string;
  line: number;
  severity: "error" | "warning";
  message: string;
}

/** What the panel shows. */
export interface PanelAnswer {
  /** The server's name (`rust-analyzer`). */
  server: string;
  state: ServerState;
  /** What it does while busy (`indexing or checking`). */
  busy: string;
  /** Why it did not start. */
  reason: string | null;
  /** Its own word on its health, when not good. */
  health: string | null;
  errors: number;
  warnings: number;
  /** The files with errors or warnings. */
  files: number;
  /** The first ones, errors first. */
  problems: Problem[];
}

/** The most problems listed, as the backend answers them. */
export const SHOWN = 5;

const isCount = (v: unknown): v is number => typeof v === "number" && Number.isSafeInteger(v) && v >= 0;
const text = (v: unknown): string | null => (typeof v === "string" ? v : null);

function asProblem(v: unknown): Problem | null {
  if (typeof v !== "object" || v === null) return null;
  const p = v as Record<string, unknown>;
  const path = text(p.path);
  const message = text(p.message);
  if (path === null || message === null || !isCount(p.line) || p.line < 1) return null;
  if (p.severity !== "error" && p.severity !== "warning") return null;
  return { path, line: p.line, severity: p.severity, message };
}

/** The backend's answer, checked; `null` when it is not one. */
export function asAnswer(v: unknown): PanelAnswer | null {
  if (typeof v !== "object" || v === null) return null;
  const a = v as Record<string, unknown>;
  const server = text(a.server);
  const state = STATES.find((s) => s === a.state);
  if (server === null || state === undefined || !isCount(a.errors) || !isCount(a.warnings) || !isCount(a.files)) return null;
  if (!Array.isArray(a.problems)) return null;
  const problems = a.problems.map(asProblem).filter((p): p is Problem => p !== null).slice(0, SHOWN);
  return {
    server,
    state,
    busy: text(a.busy) ?? "",
    reason: text(a.reason),
    health: text(a.health),
    errors: a.errors,
    warnings: a.warnings,
    files: a.files,
    problems,
  };
}

/** How a server's state is drawn: the `ui-status` state and its words. */
export function stateLook(state: ServerState): { state: StatusState; words: Key } {
  switch (state) {
    case "running":
      return { state: "succeeded", words: "state.running" };
    case "busy":
      return { state: "running", words: "state.busy" };
    case "notRunning":
      return { state: "idle", words: "state.notRunning" };
    // Not installed is a state to act on, never a failure: no danger tone.
    case "missing":
      return { state: "warning", words: "state.missing" };
    case "failed":
      return { state: "failed", words: "state.failed" };
  }
}

/**
 * The address that opens `problem`'s file at its line in the Files tab; `null` for a path the
 * shell would refuse (absolute, empty or dotted segments), shown as text then.
 */
export function problemHref(problem: Problem): string | null {
  const segments = problem.path.split("/");
  if (segments.some((s) => s === "" || s === "." || s === ".." || s.includes("\\"))) return null;
  return workspaceLink(["files", ...segments], { line: String(problem.line) });
}

/** A problem's key in the list: its place, unique among the problems listed. */
export function problemKey(problem: Problem, index: number): string {
  return `${String(index)}:${problem.path}:${String(problem.line)}`;
}

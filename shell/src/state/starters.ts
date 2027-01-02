// The starter plugins the New workspace dialog offers (Dashboard, Files, Git, Terminal): what each
// row of its "Start with" shows, from `plugin.details` and the Folder field. A plugin that needs
// the workspace's folder is told from what it asks (a `wasm` backend with a `${workspace}` file
// root, as the Dashboard's `${workspace}/.papote/dashboard`, the roots the core flags `noFolder`
// without a folder, or the `terminal` capability), never from a list of ids; after the workspace
// is created, the core's plan judges again (state/starterAdd.ts). Pure.

import type { PluginDetails } from "@bindings/PluginDetails";
import { RpcFailure, codes } from "../api/rpc";

/**
 * The plugins offered, in the order shown and added: the default tab order's (plugins/slots.ts,
 * CORE_TAB_PLUGINS), so the list reads as the tabs the workspace opens with, Dashboard first.
 */
export const STARTERS = ["dashboard", "files", "git", "terminal"] as const;
export type StarterId = (typeof STARTERS)[number];

/** What `plugin.details` answered for one starter. */
export type StarterRead =
  | { status: "loading" }
  | { status: "ready"; details: PluginDetails }
  /** Not installed here (`-32001`). */
  | { status: "missing" }
  /** Any other failure. */
  | { status: "unreadable" };

/** A failed `plugin.details`, as a row reads it. */
export function readFailure(error: unknown): StarterRead {
  return error instanceof RpcFailure && error.code === codes.notFound ? { status: "missing" } : { status: "unreadable" };
}

/** `${workspace}`, or a path under it. */
const WORKSPACE_ROOT = /^\$\{workspace\}(?:[\\/]|$)/;

/**
 * Whether it does not work without the workspace's folder: a `wasm` backend with a `${workspace}`
 * file root (the core flags it `noFolder` and it does not start), or the `terminal` capability,
 * whose sessions start in the workspace's folder (without one the core refuses them: "this
 * workspace has no folder", requests_terminal_create.rs).
 */
export function needsWorkspaceFolder(details: PluginDetails): boolean {
  if (details.permissions.host.includes("terminal")) return true;
  if (details.backend !== "wasm") return false;
  const { read, write, cache } = details.permissions.files;
  return [...read, ...write, ...cache].some((root) => WORKSPACE_ROOT.test(root));
}

export type RowState = "checking" | "ready" | "needsFolder" | "missing" | "unreadable" | "needsOthers";

export interface StarterRow {
  id: StarterId;
  state: RowState;
  ticked: boolean;
  disabled: boolean;
}

/**
 * One row: `choice` is the person's tick (true until they untick it), kept while the row is off,
 * so a folder typed again ticks it again unless they unticked it. While its details load, the row
 * shows that choice, disabled.
 */
export function starterRow(id: StarterId, read: StarterRead, choice: boolean, hasFolder: boolean): StarterRow {
  const off = (state: RowState): StarterRow => ({ id, state, ticked: false, disabled: true });
  switch (read.status) {
    case "loading":
      return { id, state: "checking", ticked: choice, disabled: true };
    case "missing":
    case "unreadable":
      return off(read.status);
    case "ready":
      // A plugin that requires others is not offered: this dialog shows one plugin's asks each.
      if (read.details.requires.length > 0) return off("needsOthers");
      if (!hasFolder && needsWorkspaceFolder(read.details)) return off("needsFolder");
      return { id, state: "ready", ticked: choice, disabled: false };
  }
}

/** The main button: Continue to the permissions while any row is ticked, else Create as without starters. */
export function mainAction(rows: readonly StarterRow[]): "continue" | "create" {
  return rows.some((r) => r.ticked) ? "continue" : "create";
}

/** Whether every read has answered. */
export function settled(reads: Readonly<Record<StarterId, StarterRead>>): boolean {
  return STARTERS.every((id) => reads[id].status !== "loading");
}

/** The details of the rows ticked and ready, in order: what step 2 shows and creating adds. */
export function chosenDetails(rows: readonly StarterRow[], reads: Readonly<Record<StarterId, StarterRead>>): PluginDetails[] {
  const out: PluginDetails[] = [];
  for (const row of rows) {
    const read = reads[row.id];
    if (row.ticked && row.state === "ready" && read.status === "ready") out.push(read.details);
  }
  return out;
}

/** Every starter still loading: how each opening begins. */
export function loadingReads(): Record<StarterId, StarterRead> {
  return { dashboard: { status: "loading" }, files: { status: "loading" }, git: { status: "loading" }, terminal: { status: "loading" } };
}

// Papote's own updates, the pure part (wiki: Updates and distribution › Papote updates, Where it
// shows): what the Papote card of Settings › General draws for each state the app reports, the
// times and sizes it writes, the gear's dot, and the pre-flight decision of Install and restart.
// The Tauri bridge and the store are state/updateClient.ts.

import type { ConversationState } from "@bindings/ConversationState";
import type { UpdateSettings } from "@bindings/UpdateSettings";
import type { UpdateState } from "@bindings/UpdateState";
import type { UpdateStatus } from "@bindings/UpdateStatus";
import type { TopicState } from "../api/topics";
import { agoText, installWaits } from "./updateStrings";

/** What the card draws under the version line. */
export type UpdateView =
  | { kind: "up-to-date"; checked: string }
  | { kind: "not-checked" }
  | { kind: "checking" }
  | { kind: "available"; version: string; notes: string | null }
  | { kind: "downloading"; version: string; size: string; done: number; total: number | null; percent: number | null }
  | { kind: "ready"; version: string; notes: string | null }
  | { kind: "error"; message: string }
  | { kind: "not-configured"; message: string };

/** The status as the card draws it, `now` in ms since the epoch. */
export function updateView(status: UpdateStatus, now: number): UpdateView {
  const s = status.state;
  switch (s.kind) {
    case "idle":
      return status.lastChecked === null
        ? { kind: "not-checked" }
        : { kind: "up-to-date", checked: relativeTime(status.lastChecked, now) };
    case "checking":
      return { kind: "checking" };
    case "available":
      return { kind: "available", version: s.version, notes: cleanNotes(s.notes) };
    case "downloading": {
      const total = s.total !== null && s.total > 0 ? s.total : null;
      const done = Math.max(0, s.done);
      const percent = total === null ? null : Math.min(100, Math.round((done / total) * 100));
      return { kind: "downloading", version: s.version, size: sizeText(done, total), done, total, percent };
    }
    case "ready":
      return { kind: "ready", version: s.version, notes: cleanNotes(s.notes) };
    case "error":
      return { kind: "error", message: s.message.trim() || "The update failed." };
    case "not-configured":
      return { kind: "not-configured", message: s.message.trim() || "Updates are not set up in this build." };
  }
}

/** `Version 0.2.0 · stable channel`. */
export function versionLine(status: UpdateStatus): string {
  return `Version ${status.version} · ${status.channel} channel`;
}

function cleanNotes(notes: string | null): string | null {
  return notes !== null && notes.trim() !== "" ? notes : null;
}

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/** `1 minute ago`, `3 days ago`. */
function unitsAgo(n: number, unit: "minute" | "hour" | "day"): string {
  return agoText(n, unit);
}

/** `just now`, `10 minutes ago`, `2 hours ago`, `yesterday`, `3 days ago`, then a date. */
export function relativeTime(ms: number, now: number): string {
  const ago = Math.max(0, now - ms);
  if (ago < MINUTE) return "just now";
  if (ago < HOUR) return unitsAgo(Math.floor(ago / MINUTE), "minute");
  if (ago < DAY) return unitsAgo(Math.floor(ago / HOUR), "hour");
  const days = Math.floor(ago / DAY);
  if (days === 1) return "yesterday";
  if (days < 7) return unitsAgo(days, "day");
  return `on ${new Date(ms).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" })}`;
}

/** Bytes as megabytes: one decimal under 10 MB, whole above (`0.4`, `9.5`, `38`). */
export function megabytes(bytes: number): string {
  const mb = Math.max(0, bytes) / 1_000_000;
  return mb < 10 ? (Math.round(mb * 10) / 10).toFixed(1) : String(Math.round(mb));
}

/** `38 of 92 MB`, or `38 MB` when the size is not known. */
export function sizeText(done: number, total: number | null): string {
  return total === null ? `${megabytes(done)} MB` : `${megabytes(done)} of ${megabytes(total)} MB`;
}

/**
 * The update the gear's dot is about, while one can be downloaded or installed and the person
 * has not said Later to its version (`laterVersion`); else null.
 */
export function gearUpdate(state: UpdateState | undefined, laterVersion: string | null): { version: string; ready: boolean } | null {
  let update: { version: string; ready: boolean } | null = null;
  if (state?.kind === "ready") update = { version: state.version, ready: true };
  else if (state?.kind === "available") update = { version: state.version, ready: false };
  return update !== null && update.version !== laterVersion ? update : null;
}

/** What Advanced's summary says it holds: `stable channel, checks at start and daily, asks before installing`. */
export function updateSettingsHint(s: UpdateSettings): string {
  const check = s.check === "manual" ? "checks only when you ask" : "checks at start and daily";
  const install = s.install === "on-quit" ? "installs when you quit" : "asks before installing";
  return `${s.channel} channel, ${check}, ${install}`;
}

/** The longest error the card shows, its ellipsis included; a longer one is cut. */
const ERROR_MAX_CHARS = 300;

/** An error of an update command (a plain string from Rust), in words for the person. */
export function errorText(error: unknown): string {
  const text: unknown = error instanceof Error ? error.message : error;
  if (typeof text !== "string" || text.trim() === "") return "Papote could not do that.";
  const clean = text.replace(/\s+/g, " ").trim();
  return clean.length > ERROR_MAX_CHARS ? `${clean.slice(0, ERROR_MAX_CHARS - 1)}…` : clean;
}

/** A conversation whose turn is running, as the pre-flight lists it. */
export interface RunningConversation {
  id: string;
  title: string;
  workspace: string;
  workspaceName: string;
  updatedAt: number;
}

/** One workspace's subscription, as the pre-flight reads it. */
export interface WorkspaceConversations {
  slug: string;
  name: string;
  status: TopicState<unknown>["status"];
  conversations: readonly { id: string; title: string; state: ConversationState; updatedAt: number }[];
}

/**
 * Whether Install and restart may go at once: `loading` while a workspace is still being read,
 * `clear` when no turn runs, `running` with the conversations whose turn runs, `unknown` when a
 * workspace could not be read (and none known runs), so the person decides.
 * A conversation waiting on the person (`needs-you`) is not running: it may wait for days.
 */
export type Preflight =
  | { kind: "loading" }
  | { kind: "clear" }
  | { kind: "running"; conversations: RunningConversation[] }
  | { kind: "unknown"; workspaces: string[] };

export function preflight(workspaces: readonly WorkspaceConversations[]): Preflight {
  const running: RunningConversation[] = [];
  const unreadable: string[] = [];
  let loading = false;
  for (const ws of workspaces) {
    if (ws.status === "loading") loading = true;
    else if (ws.status === "error") unreadable.push(ws.name);
    for (const c of ws.conversations) {
      if (c.state === "working") {
        running.push({ id: c.id, title: c.title, workspace: ws.slug, workspaceName: ws.name, updatedAt: c.updatedAt });
      }
    }
  }
  if (running.length > 0) {
    running.sort((a, b) => b.updatedAt - a.updatedAt);
    return { kind: "running", conversations: running };
  }
  if (loading) return { kind: "loading" };
  if (unreadable.length > 0) return { kind: "unknown", workspaces: unreadable };
  return { kind: "clear" };
}

/** What a pre-flight does with the watch's answer: wait for it, go at once, or ask the person. */
export function preflightDecision(pf: Preflight): "wait" | "go" | "ask" {
  if (pf.kind === "loading") return "wait";
  return pf.kind === "clear" ? "go" : "ask";
}

/** `Installs when 2 conversations finish`. */
export function installWaitText(running: number): string {
  if (Number.isNaN(running) || running <= 0) return "Installing…";
  return installWaits(running);
}

/** The line the card shows while the install waits for the running turns. */
export function waitLine(pf: Preflight): string {
  switch (pf.kind) {
    case "running":
      return installWaitText(pf.conversations.length);
    case "unknown":
      return `Waits: Papote cannot read the conversations of ${pf.workspaces.join(", ")}`;
    default:
      return "Installs when the running conversations finish";
  }
}

/** Every kind of UpdateState, as a record so the typecheck fails when the bindings add one. */
const KNOWN_KINDS: Record<UpdateState["kind"], true> = {
  idle: true,
  checking: true,
  available: true,
  downloading: true,
  ready: true,
  error: true,
  "not-configured": true,
};
const KINDS: readonly string[] = Object.keys(KNOWN_KINDS);

/**
 * The `update-status` event's payload, checked enough that the card cannot throw on it: a
 * malformed one is dropped (null) and the last good status stays.
 */
export function asUpdateStatus(value: unknown): UpdateStatus | null {
  if (typeof value !== "object" || value === null) return null;
  const v = value as Record<string, unknown>;
  if (typeof v.version !== "string" || (v.channel !== "stable" && v.channel !== "beta")) return null;
  if (v.lastChecked !== null && !finite(v.lastChecked)) return null;
  // The statuses' order (bindings/UpdateStatus.ts): a whole number the app counts up from 1. Past
  // 2^53 a number no longer counts one by one, so it could not order anything.
  if (!Number.isSafeInteger(v.seq) || (v.seq as number) < 0) return null;
  if (typeof v.state !== "object" || v.state === null) return null;
  const state = v.state as Record<string, unknown>;
  if (typeof state.kind !== "string" || !KINDS.includes(state.kind)) return null;
  return stateFieldsRead(state) ? (value as UpdateStatus) : null;
}

// JSON carries no NaN or Infinity; a payload that does was not sent by the app.
const finite = (n: unknown) => typeof n === "number" && Number.isFinite(n);

/** Whether the fields the card reads on `state` (of a known kind) have the types it expects. */
function stateFieldsRead(state: Record<string, unknown>): boolean {
  const str = (k: string) => typeof state[k] === "string";
  const strOrNull = (k: string) => state[k] === null || typeof state[k] === "string";
  switch (state.kind) {
    case "available":
      return str("version") && strOrNull("notes") && strOrNull("date");
    case "downloading":
      return str("version") && finite(state.done) && (state.total === null || finite(state.total));
    case "ready":
      return str("version") && strOrNull("notes");
    case "error":
    case "not-configured":
      return str("message");
    default:
      return true;
  }
}

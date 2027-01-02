// The agents last chosen in the agent chip's panel, per workspace, kept on this machine in
// localStorage (newest first, bounded): the panel's "Recently used" group (mockup: pame/Proposal 6).
// Each workspace has its own list, so another workspace's never shows; an agent that is no longer
// offered there is dropped once the workspace's agents are known. Outside a workspace there is the
// Assistant alone, and no list.

import { createSignal } from "solid-js";
import { readStoredJson, writeStored } from "./browserStorage";
import { serverKeyPrefix } from "./serverStorage";

/** How many names are kept per workspace; the panel shows {@link RECENT_SHOWN}. */
export const RECENT_KEPT = 8;
/** How many the panel's group shows. */
export const RECENT_SHOWN = 3;

const keyOf = (workspace: string) => `${serverKeyPrefix("recent-agents")}${workspace}`;

/** The names of a stored list: strings only, once each, at most {@link RECENT_KEPT}. */
export function readRecentAgents(raw: unknown): string[] {
  if (!Array.isArray(raw)) return [];
  const out: string[] = [];
  for (const name of raw as unknown[]) {
    if (out.length >= RECENT_KEPT) break;
    if (typeof name === "string" && name !== "" && !out.includes(name)) out.push(name);
  }
  return out;
}

/** `list` with `name` first, its older place gone, cut to {@link RECENT_KEPT}. */
export function withRecentAgent(list: readonly string[], name: string): string[] {
  return [name, ...list.filter((n) => n !== name)].slice(0, RECENT_KEPT);
}

const cache = new Map<string, string[]>();
const [version, setVersion] = createSignal(0);

/** The workspace's names, read from storage the first time they are asked for. Reactive. */
export function recentAgentsOf(workspace: string | null): readonly string[] {
  version();
  if (workspace === null) return [];
  const key = keyOf(workspace);
  let list = cache.get(key);
  if (list === undefined) {
    list = readRecentAgents(readStoredJson(key));
    cache.set(key, list);
  }
  return list;
}

function save(workspace: string, list: string[]): void {
  const key = keyOf(workspace);
  cache.set(key, list);
  writeStored(key, list.length === 0 ? null : JSON.stringify(list));
  setVersion((v) => v + 1);
}

/** Notes that `name` was chosen in `workspace`'s panel; nothing outside a workspace. */
export function recordRecentAgent(workspace: string | null, name: string): void {
  if (workspace === null) return;
  save(workspace, withRecentAgent(recentAgentsOf(workspace), name));
}

/** Forgets the names `available` no longer holds (an agent file deleted, a plugin removed). */
export function pruneRecentAgents(workspace: string | null, available: readonly string[]): void {
  if (workspace === null) return;
  const list = recentAgentsOf(workspace);
  const left = list.filter((n) => available.includes(n));
  if (left.length !== list.length) save(workspace, left);
}

/** Forgets what the shell holds in memory, so the next read is the storage's (tests). */
export function forgetRecentAgents(): void {
  cache.clear();
  setVersion((v) => v + 1);
}

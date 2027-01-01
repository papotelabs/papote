// What the person last opened from the header search, per workspace (none: `-`), kept on this
// machine in localStorage, newest first and bounded: the "Recent" of the empty field (mockup
// search/redo 1). An entry is stored as data and read back through the same checks as an answer;
// one whose subject is gone (a conversation or a workspace deleted, a plugin removed) is dropped
// once the list that says so was read.

import { createSignal } from "solid-js";
import type { Hit, HitRef } from "../keys/searchHits";
import { RANK_ELSEWHERE } from "../keys/searchRank";
import { readResult } from "../keys/searchResults";
import { isRecord } from "../api/json";
import { readStoredJson, writeStored } from "./browserStorage";
import { isSecretId } from "./secretConversation";
import { serverKeyPrefix } from "./serverStorage";

/** How many entries are kept per workspace. */
export const RECENT_MAX = 12;

export interface RecentEntry {
  kind: string;
  key: string;
  title: string;
  detail: string | null;
  icon: string | null;
  /** When it was opened, in ms. */
  at: number;
  ref: Exclude<HitRef, { type: "ask" } | { type: "clear-recent" } | { type: "retry" }>;
}

const str = (v: unknown): string | null => (typeof v === "string" && v !== "" ? v : null);

/** A conversation's workspace as stored: none stored (an older entry) is `here`, the list's own. */
function workspaceOf(raw: Record<string, unknown>, here: string | null): string | null | undefined {
  if (!("workspace" in raw)) return here;
  if (raw.workspace === null) return null;
  return str(raw.workspace) ?? undefined;
}

function refOf(raw: unknown, here: string | null): RecentEntry["ref"] | null {
  if (!isRecord(raw)) return null;
  const command = str(raw.command);
  const id = str(raw.id);
  switch (raw.type) {
    case "command": return command === null ? null : { type: "command", command };
    case "workspace": { const slug = str(raw.slug); return slug === null ? null : { type: "workspace", slug }; }
    case "conversation": {
      const workspace = workspaceOf(raw, here);
      return id === null || workspace === undefined ? null : { type: "conversation", id, workspace };
    }
    case "settings": {
      const page = str(raw.page);
      const plugin = str(raw.plugin);
      return page === null && plugin === null ? null : { type: "settings", page, plugin, anchor: str(raw.anchor) };
    }
    case "result": {
      const r = isRecord(raw.result) ? raw.result : null;
      const provider = str(r?.provider);
      const plugin = str(r?.plugin);
      const result = r && provider && plugin ? readResult(r, provider, plugin, str(r.group) ?? "") : null;
      return result === null ? null : { type: "result", result };
    }
    default: return null;
  }
}

/**
 * The entries of a stored list, the malformed and repeated ones left out, at most `RECENT_MAX`.
 * `here`: the workspace whose list it is (a conversation stored without one is of it).
 */
export function readRecent(raw: unknown, here: string | null = null): RecentEntry[] {
  if (!Array.isArray(raw)) return [];
  const out: RecentEntry[] = [];
  for (const e of raw as unknown[]) {
    if (out.length >= RECENT_MAX) break;
    if (!isRecord(e)) continue;
    const kind = str(e.kind);
    const key = str(e.key);
    const title = str(e.title);
    const ref = refOf(e.ref, here);
    if (kind === null || key === null || title === null || ref === null || typeof e.at !== "number" || out.some((x) => x.key === key)) continue;
    out.push({ kind, key, title: title.slice(0, 200), detail: str(e.detail)?.slice(0, 300) ?? null, icon: str(e.icon), at: e.at, ref });
  }
  return out;
}

/** `list` with `entry` first, its older copy gone, cut to `RECENT_MAX`. */
export function withRecent(list: readonly RecentEntry[], entry: RecentEntry): RecentEntry[] {
  return [entry, ...list.filter((e) => e.key !== entry.key)].slice(0, RECENT_MAX);
}

/** The entry a row opened makes; none for "Ask in a new conversation", Recent's Clear nor Retry. */
export function entryOf(hit: Hit, at: number): RecentEntry | null {
  if (hit.ref.type === "ask" || hit.ref.type === "clear-recent" || hit.ref.type === "retry") return null;
  // A secret conversation is never noted: no title or id of it reaches storage.
  if (hit.ref.type === "conversation" && isSecretId(hit.ref.id)) return null;
  return { kind: hit.kind, key: hit.key, title: hit.title, detail: hit.detail, icon: hit.icon, at, ref: hit.ref };
}

/** A Recent row, drawn as the others. */
export function hitOf(entry: RecentEntry): Hit {
  return {
    key: entry.key, kind: entry.kind, title: entry.title, mark: null, rank: RANK_ELSEWHERE, detail: entry.detail, snippet: null,
    icon: entry.icon, state: null, when: entry.at, keys: null, secondary: false, ref: entry.ref,
  };
}

const keyOf = (workspace: string | null) => `${serverKeyPrefix("search-recent")}${workspace ?? "-"}`;

/** Each storage key's entries, as read or last saved. */
const cache = new Map<string, RecentEntry[]>();
const [version, setVersion] = createSignal(0);

/** The workspace's entries, read from storage the first time they are asked for. Reactive. */
export function recentOf(workspace: string | null): RecentEntry[] {
  version();
  const key = keyOf(workspace);
  let list = cache.get(key);
  if (list === undefined) {
    list = readRecent(readStoredJson(key), workspace);
    cache.set(key, list);
  }
  return list;
}

function save(workspace: string | null, list: RecentEntry[]): void {
  const key = keyOf(workspace);
  cache.set(key, list);
  writeStored(key, list.length === 0 ? null : JSON.stringify(list));
  setVersion((v) => v + 1);
}

/** Notes that `hit` was opened. */
export function recordRecent(workspace: string | null, hit: Hit, now: number = Date.now()): void {
  const entry = entryOf(hit, now);
  if (entry !== null) save(workspace, withRecent(recentOf(workspace), entry));
}

/** Forgets the entries of `keys` (their subject is gone). */
export function dropRecent(workspace: string | null, keys: readonly string[]): void {
  if (keys.length === 0) return;
  const list = recentOf(workspace);
  const left = list.filter((e) => !keys.includes(e.key));
  if (left.length !== list.length) save(workspace, left);
}

export function clearRecent(workspace: string | null): void {
  save(workspace, []);
}

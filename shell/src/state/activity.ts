// The Activity pane's data: the workspace's log of what its plugins reached (network, programs,
// secrets, the proxy, files), from the topic `workspace/<slug>/activity`.
//
// The snapshot is the live window, the newest `capacity` entries, in SLOT order, not time order:
// each new entry takes the next slot, the oldest one's once the window is full, so a slot says
// nothing about an entry's number (the server seeds the window from its store at start). Each
// patch `set ["entries", slot]` appends or replaces that oldest entry. The topic layer applies
// those patches in place (api/topics.ts), so an entry keeps its store object, and with it its
// row, until a newer entry takes its slot. The pane only orders and filters references here:
// newest first, by `number`, never by slot. The subscription is `useActivity` (client.ts);
// entries older than the window come from `activity.list` (activityPaging.ts).

import type { ActivityEntry } from "@bindings/ActivityEntry";
import type { ActivityInterface } from "@bindings/ActivityInterface";
import type { ActivityOutcome } from "@bindings/ActivityOutcome";

/** The outcome filter: every entry, or only those that ended so. */
export type OutcomeFilter = "all" | ActivityOutcome;

export interface ActivityFilter {
  /** A plugin id, or null for every plugin. */
  plugin: string | null;
  outcome: OutcomeFilter;
}

/** The entries newest first; the same objects, so a row is kept while its entry is. */
export function newestFirst(entries: readonly ActivityEntry[]): ActivityEntry[] {
  return [...entries].sort((a, b) => b.number - a.number);
}

export function matches(entry: ActivityEntry, filter: ActivityFilter): boolean {
  if (filter.plugin !== null && entry.plugin !== filter.plugin) return false;
  return filter.outcome === "all" || entry.outcome === filter.outcome;
}

/** The plugins the log names, sorted by id: the plugin filter's choices. */
export function pluginsSeen(entries: readonly ActivityEntry[]): string[] {
  return [...new Set(entries.map((e) => e.plugin))].sort((a, b) => a.localeCompare(b));
}

/** How many entries ended so. */
export function countOutcome(entries: readonly ActivityEntry[], outcome: ActivityOutcome): number {
  let n = 0;
  for (const e of entries) if (e.outcome === outcome) n += 1;
  return n;
}

export const INTERFACE_LABEL: Record<ActivityInterface, string> = {
  http: "HTTP",
  sockets: "Sockets",
  process: "Program",
  secrets: "Secret",
  proxy: "Proxy",
  filesystem: "Files",
  grant: "Grant",
  mcp: "MCP server",
  conversation: "Conversation",
  confirm: "Confirmation",
  notify: "Notification",
  automation: "Automation",
};

export const OUTCOME_LABEL: Record<ActivityOutcome, string> = {
  allowed: "Allowed",
  refused: "Refused",
  failed: "Failed",
  revoked: "Revoked",
};

/** The grant fields a grant row names (its `reason`), as labels. */
const GRANT_FIELD: Record<string, string> = {
  "files.cache": "cache folder",
  "programs.always": "program",
  "programs.detect": "program (detect)",
  network: "network",
  embed: "embed",
  secrets: "secret",
  host: "host capability",
};

/** A grant change (an Always allow, a revoke) rather than a use. */
export const isGrant = (entry: ActivityEntry): boolean => entry.interface === "grant";

/** A grant row's words: "Always allowed <target>" or "Revoked <target>". */
export function grantText(entry: ActivityEntry): string {
  return `${entry.outcome === "revoked" ? "Revoked" : "Always allowed"} ${entry.target}`;
}

/** The label of the field a grant row changed; a field this build does not know shows as it is. */
export function grantField(entry: ActivityEntry): string {
  const reason = entry.reason ?? "";
  if (reason === "files.read" || reason === "files.write") return entry.access === "write" || reason === "files.write" ? "folder (write)" : "folder (read)";
  return Object.hasOwn(GRANT_FIELD, reason) ? (GRANT_FIELD[reason] ?? reason) : reason;
}

/** `1.2 KB`, `3.4 MB`; empty for 0 (not known, or nothing moved). */
export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "";
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value < 10 ? value.toFixed(1) : Math.round(value)} ${units[unit]}`;
}

/** The time of an entry as the log shows it: `14:05:09` today, a date and time before. */
export function formatAt(ms: number, now: number = Date.now()): string {
  const at = new Date(ms);
  const today = new Date(now);
  const time = at.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit", second: "2-digit" });
  if (at.toDateString() === today.toDateString()) return time;
  return `${at.toLocaleDateString(undefined, { day: "numeric", month: "short" })} ${time}`;
}

/** The meta line's parts, in order: interface, access, uses, bytes. */
export function metaParts(entry: ActivityEntry): string[] {
  if (isGrant(entry)) return [INTERFACE_LABEL.grant, grantField(entry)].filter((p) => p !== "");
  const parts: string[] = [INTERFACE_LABEL[entry.interface]];
  if (entry.access !== undefined) parts.push(entry.access === "write" ? "write" : "read");
  if (entry.count > 1) parts.push(`${entry.count} uses`);
  const bytes = formatBytes(entry.bytes);
  if (bytes !== "") parts.push(bytes);
  return parts;
}

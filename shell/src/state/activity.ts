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

/**
 * The type filter: every entry, plugin uses (the sandbox's interfaces: network, programs, files…),
 * or one of the interfaces the core records for agents, the person and plugins' events.
 */
export type TypeFilter = "all" | "plugin" | ActivityInterface;

/** The interfaces that are not a plugin's use of the sandbox: each is a type of its own. */
const OWN_TYPES: readonly ActivityInterface[] = ["model", "tool", "request", "user", "event"];

/** A type's own interface, or null for `all` and `plugin` (no single interface: the server cannot filter them). */
export function typeInterface(type: TypeFilter): ActivityInterface | null {
  return type === "all" || type === "plugin" ? null : type;
}

export interface ActivityFilter {
  /** A plugin id, or null for every plugin. */
  plugin: string | null;
  outcome: OutcomeFilter;
  type: TypeFilter;
}

/** The entries newest first; the same objects, so a row is kept while its entry is. */
export function newestFirst(entries: readonly ActivityEntry[]): ActivityEntry[] {
  return [...entries].sort((a, b) => b.number - a.number);
}

export function matches(entry: ActivityEntry, filter: ActivityFilter): boolean {
  if (filter.plugin !== null && entry.plugin !== filter.plugin) return false;
  if (filter.type === "plugin" ? OWN_TYPES.includes(entry.interface) : filter.type !== "all" && entry.interface !== filter.type) return false;
  return filter.outcome === "all" || entry.outcome === filter.outcome;
}

/** The plugin filter's choices, sorted by id: the plugins the log names and `more` (those added to the workspace, the one chosen). */
export function pluginsSeen(entries: readonly ActivityEntry[], more: readonly string[] = []): string[] {
  return [...new Set([...entries.map((e) => e.plugin), ...more])].sort((a, b) => a.localeCompare(b));
}

/** The `reason` of a program's start (the core's `PROCESS_STARTED`); its end is another entry. */
const STARTED = "started";

/**
 * One row per program run: a start whose end is in the list is left out, the end's row stays. An
 * end takes the oldest start of its plugin and program not yet ended; a start with no end stays
 * ("started": it still runs, or its end is not loaded). A refused program never started.
 */
export function mergeRuns(newestFirst: readonly ActivityEntry[]): ActivityEntry[] {
  const open = new Map<string, number[]>();
  const ended = new Set<number>();
  for (const e of [...newestFirst].reverse()) {
    if (e.interface !== "process" || e.outcome === "refused") continue;
    const key = `${e.plugin}\u0000${e.target}`;
    const starts = open.get(key) ?? [];
    if (e.reason === STARTED) open.set(key, [...starts, e.number]);
    else if (starts.length > 0) {
      ended.add(starts[0] ?? e.number);
      open.set(key, starts.slice(1));
    }
  }
  return newestFirst.filter((e) => !ended.has(e.number));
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
  model: "Model",
  tool: "Tool call",
  request: "Request",
  user: "You",
  event: "Event",
};

/** The interfaces the core records for agents and the person: their rows name no plugin. */
const CORE_RECORDS: readonly ActivityInterface[] = ["tool", "request", "user"];

/** A row's own glyph name (an Icon) for the interfaces that are not a plugin's use of the sandbox. */
export const INTERFACE_ICON: Partial<Record<ActivityInterface, "wrench" | "circle-help" | "message-square" | "zap">> = {
  tool: "wrench",
  request: "circle-help",
  user: "message-square",
  event: "zap",
};

/** The `data` fields a row may show, compactly; the rest of `data` is never shown. */
const DATA_FIELDS = ["decision"] as const;

/** The known, scalar fields of an entry's `data`, as text parts (`answered`); never the whole of it. */
export function dataParts(entry: ActivityEntry): string[] {
  const data = entry.data;
  if (typeof data !== "object" || data === null) return [];
  const parts: string[] = [];
  for (const field of DATA_FIELDS) {
    const value = (data as Record<string, unknown>)[field];
    if (typeof value === "string" && value !== "") parts.push(value);
  }
  return parts;
}

/** A row's main text: a plugin event's (or any entry's) summary when there is one, else a grant's words, else its target. */
export function rowText(entry: ActivityEntry): string {
  if (entry.summary !== undefined && entry.summary !== "") return entry.summary;
  if (isCoreRecord(entry)) return kindPhrase(entry) ?? (entry.kind !== undefined && entry.kind !== "" && entry.kind !== "tool.call" ? entry.kind : entry.target);
  return isGrant(entry) ? grantText(entry) : entry.target;
}

/** Whether the row's main text is plain words (a summary or a phrase from the kind), not a target to show in mono. */
export function isPlainText(entry: ActivityEntry): boolean {
  if (entry.summary !== undefined && entry.summary !== "") return true;
  return isCoreRecord(entry) && (kindPhrase(entry) !== null || (entry.kind !== undefined && entry.kind !== "" && entry.kind !== "tool.call"));
}

/** A tool, request or user record the core wrote (not a plugin's). */
function isCoreRecord(entry: ActivityEntry): boolean {
  return entry.plugin === "papote" && CORE_RECORDS.includes(entry.interface);
}

const KIND_PHRASE: Readonly<Record<string, string>> = {
  "request.ask": "Asked a question",
  "request.confirm": "Asked to confirm",
  "request.permission": "Asked for a permission",
  "request.tool": "Asked for a tool",
  "request.plugin": "Proposed a plugin",
  "request.link": "Proposed an MCP link",
  "request.lesson": "Proposed a lesson",
  "request.gate": "Asked to pass a gate",
  "request.card": "Showed a card",
  "request.agent.nested": "Called an agent (nested)",
  "request.agent.handoff": "Handed off to an agent",
  "request.agent.new": "Started a new agent",
  "request.agent.start": "Started an agent",
  "user.message": "Sent a message",
  "user.stop": "Stopped a turn",
  "user.conversation.close": "Closed a conversation",
  "user.conversation.reopen": "Reopened a conversation",
};

/** A readable phrase for a core record's kind, or null when the kind has none (a tool call, an unknown kind). */
function kindPhrase(entry: ActivityEntry): string | null {
  const kind = entry.kind ?? "";
  if (kind === "user.answer") return entry.data !== null && typeof entry.data === "object" && (entry.data as Record<string, unknown>).decision === "declined" ? "Declined a card" : "Answered a card";
  if (kind === "user.setting") return entry.target !== "" && !entry.target.startsWith("c_") ? `Changed a setting: ${entry.target}` : "Changed a setting";
  return Object.hasOwn(KIND_PHRASE, kind) ? KIND_PHRASE[kind] ?? null : null;
}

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

/** A token count, compact: `340`, `1.2k`, `12k`, `1.2M`. */
export function formatTokens(n: number): string {
  if (!Number.isFinite(n) || n < 0) return "0";
  if (n < 1000) return String(Math.round(n));
  const scaled = (value: number, suffix: string) => `${value < 10 ? (Math.floor(value * 10) / 10).toFixed(1).replace(/\.0$/, "") : Math.floor(value)}${suffix}`;
  return n < 1_000_000 ? scaled(n / 1000, "k") : scaled(n / 1_000_000, "M");
}

/** A cost given in millionths of a US dollar: `$0.0042`, `$1.25`; `<$0.0001` below that. */
export function formatCost(micros: number): string {
  if (!Number.isFinite(micros) || micros < 0) return "";
  if (micros === 0) return "$0";
  if (micros < 100) return "<$0.0001";
  const dollars = micros / 1_000_000;
  return `$${dollars >= 1 ? dollars.toFixed(2) : dollars.toFixed(4)}`;
}

/** A model request's meta parts: `Model`, its purpose, `1.2k in / 340 out`, its cost; absent ones left out. */
export function modelParts(entry: ActivityEntry): string[] {
  const parts: string[] = [INTERFACE_LABEL.model];
  if (entry.purpose !== undefined) parts.push(entry.purpose);
  const tokens: string[] = [];
  if (entry.inputTokens !== undefined) tokens.push(`${formatTokens(entry.inputTokens)} in`);
  if (entry.outputTokens !== undefined) tokens.push(`${formatTokens(entry.outputTokens)} out`);
  if (tokens.length > 0) parts.push(tokens.join(" / "));
  if (entry.costMicros !== undefined) {
    const cost = formatCost(entry.costMicros);
    if (cost !== "") parts.push(cost);
  }
  return parts;
}

/** A row's meta line: the text and whether its detail is a warning (a refusal, a failure, a non-zero exit). */
export interface RowMeta {
  /** The plugin's name, when the row shows it (not for a model request). */
  plugin: string | null;
  parts: string[];
  /** The exit code, `started` or the reason; none for a grant row. */
  detail: string;
  warn: boolean;
}

/** What a row's meta line shows for `entry`, whose plugin is called `pluginName`. */
export function rowMeta(entry: ActivityEntry, pluginName: string): RowMeta {
  const grant = isGrant(entry);
  const detail = grant ? "" : (entry.reason ?? "");
  const warn = !grant && (entry.outcome !== "allowed" || /^exit\s+(?!0\b)/i.test(detail));
  const noPlugin = entry.interface === "model" || CORE_RECORDS.includes(entry.interface);
  return { plugin: noPlugin ? null : pluginName, parts: metaParts(entry), detail, warn };
}

/** The meta line's parts, in order: interface, access, uses, bytes (a model request: see `modelParts`). */
export function metaParts(entry: ActivityEntry): string[] {
  if (isGrant(entry)) return [INTERFACE_LABEL.grant, grantField(entry)].filter((p) => p !== "");
  if (entry.interface === "model") return modelParts(entry);
  if (OWN_TYPES.includes(entry.interface)) return [INTERFACE_LABEL[entry.interface], entry.kind ?? "", ...dataParts(entry)].filter((p) => p !== "");
  const parts: string[] = [INTERFACE_LABEL[entry.interface]];
  if (entry.access !== undefined) parts.push(entry.access === "write" ? "write" : "read");
  if (entry.count > 1) parts.push(`${entry.count} uses`);
  const bytes = formatBytes(entry.bytes);
  if (bytes !== "") parts.push(bytes);
  return parts;
}

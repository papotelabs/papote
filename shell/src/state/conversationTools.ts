// The tools of a conversation, the person's side (wiki: Conversations and agents › Tools of a
// conversation): what `conversation.tools` lists, grouped and filtered for the chip panel's
// Tools entry, what Add and Remove send to `conversation.setTools`, what a refusal says, and the
// quiet lines `Conversation.toolChanges` draws in the thread. Pure, so it is tested without a
// page; the call itself is handed in.

import type { ConversationSetToolsParams } from "@bindings/ConversationSetToolsParams";
import type { ConversationTools } from "@bindings/ConversationTools";
import type { ToolChange } from "@bindings/ToolChange";
import type { ToolEntry } from "@bindings/ToolEntry";
import type { ToolsApply } from "@bindings/ToolsApply";
import { RpcFailure, codes } from "../api/rpc";
import { compareText } from "./compare";
import { ulidOf } from "./format";

/** The three tools every conversation has: no Remove. */
export const ALWAYS_PRESENT: readonly string[] = ["papote.ask", "papote.confirm", "papote.notify"];

/** Where Add and Remove reach: the conversation alone, or its agent's file too. */
export type ToolsScope = "conversation" | "file";

/** One plugin's tools (`papote`, `files`, a link's id), sorted by name. */
export interface ToolGroup {
  owner: string;
  tools: ToolEntry[];
}

/** The plugin, link or `papote` a dotted name belongs to: its first part. */
export function ownerOf(name: string): string {
  const dot = name.indexOf(".");
  return dot < 0 ? name : name.slice(0, dot);
}

/** The entries whose name holds `query` (any case), grouped by owner; owners and tools sorted. */
export function toolGroups(entries: readonly ToolEntry[], query: string): ToolGroup[] {
  const q = query.trim().toLowerCase();
  const groups = new Map<string, ToolEntry[]>();
  for (const e of entries) {
    if (q !== "" && !e.name.toLowerCase().includes(q)) continue;
    const owner = ownerOf(e.name);
    const list = groups.get(owner) ?? [];
    list.push(e);
    groups.set(owner, list);
  }
  return [...groups.entries()]
    .sort(([a], [b]) => compareText(a, b))
    .map(([owner, tools]) => ({ owner, tools: [...tools].sort((a, b) => compareText(a.name, b.name)) }));
}

/** How many tools were changed here, by the person or an agent: the entry's `Tools · 2 changed`. */
export function changedCount(changes: readonly ToolChange[] | undefined): number {
  return new Set((changes ?? []).filter((c) => c.scope === "conversation").map((c) => c.tool)).size;
}

/** The Tools entry's label: `Tools`, or `Tools · 2 changed`. */
export function toolsEntryLabel(changes: readonly ToolChange[] | undefined): string {
  const n = changedCount(changes);
  return n === 0 ? "Tools" : `Tools · ${String(n)} changed`;
}

/** When a change reaches the agent, by the conversation's provider. */
export function appliesLine(applies: ToolsApply): string {
  return applies === "next-message"
    ? "A change applies from the next message: the tools of a message being answered are fixed once it starts."
    : "A change applies from the agent's next step, even in a turn running now.";
}

/** Said beside "Also in the agent's file": the file may be shared through git. */
export const FILE_WARNING =
  "This writes the agent's file: in git, it changes what this agent may do for everyone who pulls it.";

/** What the person can do with a tool here: Add, Remove, nothing, or a disabled Add with its reason. */
export type ToolButton =
  | { kind: "add" }
  | { kind: "remove" }
  | { kind: "none" }
  | { kind: "denied"; why: string };

/** The button a tool gets: `offered` is its group. Denied calls cannot be added (the level would refuse each). */
export function actionFor(entry: ToolEntry, offered: boolean, levelName: string): ToolButton {
  if (offered) return ALWAYS_PRESENT.includes(entry.name) || entry.origin === "always" ? { kind: "none" } : { kind: "remove" };
  if (entry.call === "deny") return { kind: "denied", why: `Denied by ${levelName}: change the approval level to add it.` };
  return { kind: "add" };
}

/** The params of `conversation.setTools` for one Add or Remove. */
export function setToolsParams(conversation: string, tool: string, action: "add" | "remove", scope: ToolsScope): ConversationSetToolsParams {
  const params: ConversationSetToolsParams = { conversation, ...(action === "add" ? { add: [tool] } : { remove: [tool] }) };
  if (scope === "file") params.file = true;
  return params;
}

/** `14:03`, the local time of a change. */
export function clockOf(at: number): string {
  const d = new Date(at);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

/** Why a tool is in the conversation: from the agent's file, always there, or added here (by whom, when). */
export function originLine(entry: ToolEntry, agentName: (agent: string) => string): string {
  if (entry.origin === "always") return "Always present";
  if (entry.origin === "added") {
    const c = entry.change;
    if (c === undefined) return "Added here";
    const who = c.by === "person" ? "you" : agentName(c.agent ?? "the agent");
    return `Added here by ${who} · ${clockOf(c.at)}`;
  }
  return "From the agent's file";
}

/** The thread's quiet line for a change: "You added `x` · 14:03", "Assistant added `x`: reason · 14:03". */
export function changeLine(c: ToolChange, agentName: (agent: string) => string): { who: string; verb: string; tool: string; reason: string | null; time: string } {
  return {
    who: c.by === "person" ? "You" : agentName(c.agent ?? "The agent"),
    verb: c.action === "add" ? "added" : "removed",
    tool: c.tool,
    reason: c.reason !== undefined && c.reason.trim() !== "" ? c.reason : null,
    time: clockOf(c.at),
  };
}

/** What pressing a change's line shows beyond its words; empty when there is nothing more. */
export function changeDetails(c: ToolChange): string[] {
  const out: string[] = [];
  if (c.by === "agent") out.push("Asked with papote.request_tool; your approval level or a card let it through.");
  if (c.scope === "turn") out.push("For that called agent's turn only.");
  if (c.inFile === true) out.push(c.action === "add" ? "Also written into the agent's file." : "Also taken out of the agent's file.");
  return out;
}

/** What a refused list or change says. */
export function toolsFailure(error: unknown, explain: (error: unknown) => string): string {
  if (error instanceof RpcFailure) {
    if (error.code === codes.conflict) return "This conversation has ended: its tools no longer change.";
    if (error.code === codes.notFound) return "This conversation no longer exists.";
    if (error.code === codes.busy) return "Papote is saving this conversation: try again in a moment.";
    if (error.code === codes.invalidParams) return `Refused: ${error.message}.`;
  }
  return explain(error);
}

/** The two calls, handed in: the connection in the app, a fake in tests. */
export interface ToolsCalls {
  list: (conversation: string) => Promise<ConversationTools>;
  set: (params: ConversationSetToolsParams) => Promise<ConversationTools>;
}

export type ToolsOutcome = { kind: "done"; view: ConversationTools } | { kind: "failed"; error: string };

/** Lists the conversation's tools. */
export async function listTools(calls: ToolsCalls, conversation: string, explain: (error: unknown) => string): Promise<ToolsOutcome> {
  try {
    return { kind: "done", view: await calls.list(conversation) };
  } catch (error) {
    return { kind: "failed", error: toolsFailure(error, explain) };
  }
}

/** Adds or removes one tool; a denied Add or a Remove of an always-present tool is said before any call. */
export async function changeTool(
  calls: ToolsCalls,
  view: ConversationTools,
  conversation: string,
  tool: string,
  action: "add" | "remove",
  scope: ToolsScope,
  levelName: string,
  explain: (error: unknown) => string,
): Promise<ToolsOutcome> {
  const entry = (action === "add" ? view.notOffered : view.offered).find((e) => e.name === tool);
  if (entry !== undefined) {
    const allowed = actionFor(entry, action === "remove", levelName);
    if (allowed.kind === "denied") return { kind: "failed", error: allowed.why };
    if (allowed.kind === "none") return { kind: "failed", error: `${tool} is always present: it cannot be removed.` };
  }
  try {
    return { kind: "done", view: await calls.set(setToolsParams(conversation, tool, action, scope)) };
  } catch (error) {
    return { kind: "failed", error: toolsFailure(error, explain) };
  }
}

/** Crockford's base32, the time part of a ULID. */
const B32 = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/** The milliseconds a prefixed ULID (`m_01J…`) was made at; NaN for an id that is none. */
export function ulidTime(id: string): number {
  const ulid = ulidOf(id).toUpperCase();
  if (ulid.length < 10) return Number.NaN;
  let ms = 0;
  for (const ch of ulid.slice(0, 10)) {
    const v = B32.indexOf(ch);
    if (v < 0) return Number.NaN;
    ms = ms * 32 + v;
  }
  return ms;
}

/** The thread's keys with `t:<index>` put before the first message or card made after each change. */
export function withToolLines(keys: readonly string[], changes: readonly ToolChange[] | undefined): string[] {
  if (changes === undefined || changes.length === 0) return [...keys];
  const order = changes.map((c, i) => ({ at: c.at, key: `t:${String(i)}` })).sort((a, b) => a.at - b.at);
  const out: string[] = [];
  let next = 0;
  for (const key of keys) {
    const at = ulidTime(key.slice(2));
    for (let c = order[next]; c !== undefined && !Number.isNaN(at) && c.at < at; c = order[next]) {
      out.push(c.key);
      next++;
    }
    out.push(key);
  }
  return [...out, ...order.slice(next).map((c) => c.key)];
}

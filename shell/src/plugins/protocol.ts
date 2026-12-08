// The shell's side of the worker↔shell contract: the messages and records themselves are
// defined once, in @papote/plugin (packages/plugin/src/protocol.ts), shared with plugin views.
// What stays here is the shell's own guard: a worker is untrusted, so everything it posts is
// read through these parsers before the runtime or the tree acts on it.

import { ANNOUNCE_TEXT_MAX, TONES, type AnnounceMessage, type MutationRecord, type Tone, type ToastMessage, type WireNode, type WorkerMessage } from "@papote/plugin";
import { isRecord } from "../api/patch";
import { parseNavigate, type NavigateRefusal } from "./navigate";
import { parseSuggest, type ReadSuggest } from "./suggestions";

export {
  ROOT_ID,
  VIEW_API,
  type MutationRecord,
  type NavigateMessage,
  type RefusalCode,
  type ShellMessage,
  type ThemeInfo,
  type ToastMessage,
  type ViewSize,
  type WireNode,
} from "@papote/plugin";

/** A worker's message once sorted: a batch's records are still unread (`parseRecord` reads each). */
export type ReceivedMessage = Exclude<WorkerMessage, { t: "mutations" } | { t: "suggest" }> | { t: "mutations"; records: unknown[] } | ReadSuggest | NavigateRefusal;

/** Sorts what a worker posted; `null` for anything that is not a message of the contract. */
export function parseWorkerMessage(data: unknown): ReceivedMessage | null {
  if (!isRecord(data)) return null;
  switch (data.t) {
    case "mutations":
      return Array.isArray(data.records) ? { t: "mutations", records: data.records as unknown[] } : null;
    case "call":
      return parseCall(data);
    case "pong":
      return { t: "pong" };
    case "error":
      return {
        t: "error",
        code: typeof data.code === "string" ? data.code : "exception",
        message: typeof data.message === "string" ? data.message : "The view reported an error.",
      };
    case "toast":
      return parseToast(data);
    case "navigate":
      return parseNavigate(data);
    case "announce":
      return parseAnnounce(data);
    case "suggest":
      return parseSuggest(data);
    case "config":
      return parseConfig(data);
    case "command":
      return parseCommand(data);
    default:
      return null;
  }
}

/** The arguments of a call or a command: an object, none, or null (then they are none); anything else is no message. */
function argsOf(args: unknown): Record<string, unknown> | null {
  if (args === undefined || args === null) return {};
  return isRecord(args) ? args : null;
}

function parseCall(data: Record<string, unknown>): ReceivedMessage | null {
  const { id, handler } = data;
  if (typeof id !== "number" || !Number.isInteger(id) || typeof handler !== "string" || handler === "") return null;
  const args = argsOf(data.args);
  return args === null ? null : { t: "call", id, handler, args };
}

/** A hosted view writes its settings back to its host: a plain object only, its id an integer. */
function parseConfig(data: Record<string, unknown>): ReceivedMessage | null {
  const { id, config } = data;
  if (typeof id !== "number" || !Number.isInteger(id) || !isRecord(config)) return null;
  return { t: "config", id, config };
}

function parseCommand(data: Record<string, unknown>): ReceivedMessage | null {
  const { node, name } = data;
  if (typeof node !== "string" || typeof name !== "string" || name === "") return null;
  const args = argsOf(data.args);
  return args === null ? null : { t: "command", node, name, args };
}

/** Reads an `announce`: one line, cut; blank is nothing; `assertive` only when exactly true. */
function parseAnnounce(data: Record<string, unknown>): AnnounceMessage | null {
  if (typeof data.text !== "string") return null;
  const text = data.text.replace(/\s+/g, " ").trim().slice(0, ANNOUNCE_TEXT_MAX);
  if (text === "") return null;
  return data.assertive === true ? { t: "announce", text, assertive: true } : { t: "announce", text };
}

/** A toast's text, id and action label are cut to these lengths (wiki: Remote rendering, As built). */
export const TOAST_TEXT_MAX = 200;
export const TOAST_ID_MAX = 64;
export const TOAST_LABEL_MAX = 40;

/**
 * Reads a `toast`: a blank text is no toast; a bad id, tone or time is left out; an action
 * without a usable id is left out (its press could not be told back).
 */
export function parseToast(data: Record<string, unknown>): ToastMessage | null {
  if (typeof data.text !== "string" || data.text.trim() === "") return null;
  const toast: ToastMessage = { t: "toast", text: data.text.trim().slice(0, TOAST_TEXT_MAX) };
  if (typeof data.id === "string" && data.id !== "" && data.id.length <= TOAST_ID_MAX) toast.id = data.id;
  if (typeof data.tone === "string" && (TONES as readonly string[]).includes(data.tone)) toast.tone = data.tone as Tone;
  if (typeof data.timeoutMs === "number" && Number.isFinite(data.timeoutMs)) toast.timeoutMs = data.timeoutMs;
  const action = data.action;
  if (toast.id !== undefined && isRecord(action) && typeof action.label === "string" && action.label.trim() !== "") {
    toast.action = { label: action.label.trim().slice(0, TOAST_LABEL_MAX) };
  }
  return toast;
}

/** Reads one mutation record; `null` when it does not have the contract's shape. */
export function parseRecord(value: unknown): MutationRecord | null {
  if (!isRecord(value)) return null;
  switch (value.op) {
    case "insert": {
      const node = parseNode(value.node, 0);
      if (typeof value.parent !== "string" || !isIndex(value.index) || !node) return null;
      return { op: "insert", parent: value.parent, index: value.index, node };
    }
    case "remove":
      if (typeof value.parent !== "string" || !isIndex(value.index)) return null;
      return { op: "remove", parent: value.parent, index: value.index };
    case "text":
      if (typeof value.id !== "string" || typeof value.data !== "string") return null;
      return { op: "text", id: value.id, data: value.data };
    case "prop": {
      if (typeof value.id !== "string" || typeof value.name !== "string") return null;
      const record: MutationRecord = { op: "prop", id: value.id, name: value.name, value: value.value ?? null };
      if (typeof value.seq === "number") record.seq = value.seq;
      return record;
    }
    default:
      return null;
  }
}

/**
 * Deeper trees are refused: a view has no reason to nest this far. The root's children are at
 * depth 0; the tree holds the same cap across inserts (`ViewTree`), not only within one.
 */
export const MAX_DEPTH = 64;

function isIndex(value: unknown): value is number {
  return typeof value === "number" && Number.isInteger(value) && value >= 0;
}

function parseNode(value: unknown, depth: number): WireNode | null {
  if (!isRecord(value) || typeof value.id !== "string" || value.id === "" || depth > MAX_DEPTH) return null;
  if (value.kind === "text") {
    return typeof value.data === "string" ? { id: value.id, kind: "text", data: value.data } : null;
  }
  if (value.kind !== "element" || typeof value.tag !== "string") return null;
  const props = value.props ?? {};
  const events = value.events ?? [];
  const children = value.children ?? [];
  if (!isRecord(props) || !Array.isArray(events) || !Array.isArray(children)) return null;
  if (!events.every((e): e is string => typeof e === "string")) return null;
  const parsed: WireNode[] = [];
  for (const child of children) {
    const node = parseNode(child, depth + 1);
    if (!node) return null;
    parsed.push(node);
  }
  return { id: value.id, kind: "element", tag: value.tag, props: { ...props }, events: [...events], children: parsed };
}

// The shell's side of the worker↔shell contract: the messages and records themselves are
// defined once, in @papote/plugin (packages/plugin/src/protocol.ts), shared with plugin views.
// What stays here is the shell's own guard: a worker is untrusted, so everything it posts is
// read through these parsers before the runtime or the tree acts on it.

import { ANNOUNCE_TEXT_MAX, TOAST_CAUSE_MAX, TONES, httpsHref, type AnnounceMessage, type MutationRecord, type Tone, type ToastMessage, type WireNode, type WorkerMessage } from "@papote/plugin";
import { isRecord } from "../api/patch";
import { parseNavigate, type NavigateRefusal } from "./navigate";
import { parseSuggest, type ReadSuggest } from "./suggestions";
import { parseAsk, type ReadAsk } from "./viewAsks";
import { parseAutomation, type ReadAutomation } from "./viewAutomation";
import { parseState, type ReadState } from "./viewState";

export {
  ROOT_ID,
  VIEW_API,
  type CallProgress,
  type MutationRecord,
  type NavigateMessage,
  type RefusalCode,
  type ShellMessage,
  type ThemeInfo,
  type ToastMessage,
  type ViewSize,
  type ViewWorkspace,
  type WireNode,
} from "@papote/plugin";

/** A worker's message once sorted: a batch's records are still unread (`parseRecord` reads each). */
export type ReceivedMessage =
  | Exclude<WorkerMessage, { t: "mutations" | "suggest" | "copy-text" | "propose" | "notify" | "start" | "watch-turns" | "state-get" | "state-set" | "automation" }>
  | { t: "mutations"; records: unknown[] }
  | { t: "copy-text"; id: number; text: string | null }
  | ReadSuggest
  | ReadAsk
  | ReadState
  | ReadAutomation
  | NavigateRefusal;

function parseError(data: Record<string, unknown>): ReceivedMessage {
  return {
    t: "error",
    code: typeof data.code === "string" ? data.code : "exception",
    message: typeof data.message === "string" ? data.message : "The view reported an error.",
  };
}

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
      return parseError(data);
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
    case "open-external":
      return typeof data.url === "string" && isId(data.id) ? { t: "open-external", id: data.id, url: data.url } : null;
    case "copy-text":
      // A text that is not a string is read as null and refused (`too-large`), not dropped unanswered.
      return isId(data.id) ? { t: "copy-text", id: data.id, text: typeof data.text === "string" ? data.text : null } : null;
    case "propose":
    case "notify":
    case "start":
    case "watch-turns":
      // A malformed ask with an id is read as refused (answered `invalid`), not dropped unanswered.
      return parseAsk(data);
    case "state-get":
    case "state-set":
      // As an ask: a malformed one with an id is answered `invalid`.
      return parseState(data);
    case "automation":
      // As an ask: a malformed one with an id is answered `invalid`.
      return parseAutomation(data);
    case "unsaved-docs":
      return isId(data.id) ? { t: "unsaved-docs", id: data.id } : null;
    case "unsaved-forget":
      // A bad `doc` is refused by the answer (editor/unsavedList.ts), so the view hears back.
      return isId(data.id) ? { t: "unsaved-forget", id: data.id, doc: typeof data.doc === "string" ? data.doc : "" } : null;
    default:
      return null;
  }
}

const isId = (id: unknown): id is number => typeof id === "number" && Number.isInteger(id);

/** The arguments of a call or a command: an object, none, or null (then they are none); anything else is no message. */
function argsOf(args: unknown): Record<string, unknown> | null {
  if (args === undefined || args === null) return {};
  return isRecord(args) ? args : null;
}

function parseCall(data: Record<string, unknown>): ReceivedMessage | null {
  const { id, handler } = data;
  if (typeof id !== "number" || !Number.isInteger(id) || typeof handler !== "string" || handler === "") return null;
  const args = argsOf(data.args);
  if (args === null) return null;
  // Only `true` asks for progress: anything else is a call as before.
  return data.progress === true ? { t: "call", id, handler, args, progress: true } : { t: "call", id, handler, args };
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

/** A toast's text (with an ellipsis), id and action label are cut to these lengths (wiki: Remote rendering, As built). */
export const TOAST_TEXT_MAX = 600;
export const TOAST_ID_MAX = 64;
export const TOAST_LABEL_MAX = 40;

/**
 * Reads a `toast`: a blank text is no toast; a bad id, tone or time is left out; an action
 * without a usable id is left out (its press could not be told back), unless it has an `open`
 * the shell opens itself; an action whose `open` is not a well-formed `https:` address is left out.
 */
export function parseToast(data: Record<string, unknown>): ToastMessage | null {
  if (typeof data.text !== "string" || data.text.trim() === "") return null;
  const toast: ToastMessage = { t: "toast", text: cutToast(data.text.trim()) };
  if (typeof data.id === "string" && data.id !== "" && data.id.length <= TOAST_ID_MAX) toast.id = data.id;
  if (typeof data.tone === "string" && (TONES as readonly string[]).includes(data.tone)) toast.tone = data.tone as Tone;
  if (typeof data.timeoutMs === "number" && Number.isFinite(data.timeoutMs)) toast.timeoutMs = data.timeoutMs;
  if (typeof data.cause === "string" && data.cause.trim() !== "") toast.cause = data.cause.trim().slice(0, TOAST_CAUSE_MAX);
  const action = data.action;
  if (!isRecord(action) || typeof action.label !== "string" || action.label.trim() === "") return toast;
  const label = action.label.trim().slice(0, TOAST_LABEL_MAX);
  if (action.open === undefined) {
    if (toast.id !== undefined) toast.action = { label };
    return toast;
  }
  // An address that may not open drops the action: its button would do nothing, or something else.
  const open = httpsHref(action.open);
  if (open === null) console.warn("Papote: a toast action's open must be an https: address; the action was dropped.");
  else toast.action = { label, open };
  return toast;
}

/** A toast's text, ending with `…` when it had to be cut, its line breaks kept; never half of a surrogate pair. */
function cutToast(text: string): string {
  if (text.length <= TOAST_TEXT_MAX) return text;
  return `${text.slice(0, TOAST_TEXT_MAX - 1).replace(/[\uD800-\uDBFF]$/, "").trimEnd()}…`;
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

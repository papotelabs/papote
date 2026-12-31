// The two inputs that name something of the workspace rather than hold text (wiki: Prepared
// conversations › A preset): a `file` input's path, checked with the core's rules
// (crates/papote-core/src/presets/inputs/refs.rs, `file_path`) and made relative to the workspace
// folder; a `conversation` input's choices, this workspace's conversations by title, most recent
// first; and the input a `-32602` names (`input "<name>": …`), so its field can say it. Pure.

import type { Conversation } from "@bindings/Conversation";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import type { TopicState } from "../api/topics";
import { splitPath } from "../ui/lib/fileBrowse";
import { matchOptions, type ComboChoice } from "../ui/lib/formModel";
import { byRecent, presentConversations } from "./conversationGroups";
import { titleOrUntitled } from "./conversationStrings";
import { pathValueOf } from "./pluginSettings";
import { prf } from "./preparedRefsStrings";

/** Why the core refuses a `file` path; `outside`: whole, but not in the workspace folder. */
export type FileFault = "control" | "unc" | "absolute" | "drive" | "parent" | "outside";

/** Unicode's control characters, as Rust's `char::is_control` reads them. */
const CONTROL = /\p{Cc}/u;

/** Why the core would refuse `path` as a `file` value or default; null when it takes it. Empty is taken. */
export function filePathFault(path: string): FileFault | null {
  const p = path.replaceAll("\\", "/");
  if (CONTROL.test(p)) return "control";
  if (p.startsWith("//")) return "unc";
  if (p.startsWith("/")) return "absolute";
  if (/^[A-Za-z]:/.test(p)) return "drive";
  if (p.split("/").includes("..")) return "parent";
  return null;
}

/** A fault in words. */
export function fileFaultText(fault: FileFault): string {
  return prf.t(`file.${fault}` as const);
}

/** A typed or picked path as the input holds it: `value` what the template gets, `fault` why the core would refuse it. */
export interface FileValue {
  value: string;
  fault: FileFault | null;
}

/**
 * `text` as a `file` input's value: a whole path inside `folder` made relative to it, `/`-separated;
 * a relative one with its `\` made `/`. A whole path outside the folder, or with no folder to make
 * it relative to, is kept as typed, with its fault.
 */
export function fileValueOf(folder: string | null, text: string): FileValue {
  const t = text.trim();
  if (t === "") return { value: "", fault: null };
  if (splitPath(t).root !== "") {
    const rel = folder === null ? null : pathValueOf(folder, t);
    if (rel !== null) return { value: rel, fault: filePathFault(rel) };
    return { value: t, fault: folder === null ? filePathFault(t) : "outside" };
  }
  const value = t.replaceAll("\\", "/");
  return { value, fault: filePathFault(value) };
}

/** Most conversations the picker lists at once: typing narrows the rest. */
export const MAX_CONVERSATION_CHOICES = 50;

/**
 * A `conversation` input's choices: the conversations of the snapshot whose title (or id) holds
 * `query`, most recently changed first (the conversation list's order), each by its title, the
 * id sent; at most {@link MAX_CONVERSATION_CHOICES}.
 */
export function conversationChoices(
  conversations: Readonly<Record<string, Conversation | null>>,
  query: string,
  when: (ms: number) => string,
): ComboChoice[] {
  const all = presentConversations(conversations).sort(byRecent)
    .map((c): ComboChoice => ({ value: c.id, label: titleOrUntitled(c.title), detail: when(c.updatedAt), icon: undefined }));
  return matchOptions(all, query).slice(0, MAX_CONVERSATION_CHOICES);
}

/** The title a chosen id shows: its conversation's, or the id itself when the snapshot lacks it (deleted). */
export function chosenTitle(conversations: Readonly<Record<string, Conversation | null>> | undefined, id: string): string {
  if (id === "") return "";
  const c = conversations?.[id];
  return c ? titleOrUntitled(c.title) : id;
}

/** What the dialog knows of its workspace for these inputs: still reading, a failed read, or its snapshot. */
export type WorkspaceRead =
  | { kind: "loading" }
  | { kind: "failed"; message: string }
  | { kind: "ready"; snapshot: WorkspaceSnapshot };

/** The topic's state as these inputs read it; a snapshot of another workspace (the last one's, still held) is still loading. */
export function workspaceReadOf(state: TopicState<WorkspaceSnapshot>, slug: string): WorkspaceRead {
  if (state.status === "error") return { kind: "failed", message: state.error ?? "" };
  const data = state.data;
  return data !== undefined && data.workspace.slug === slug ? { kind: "ready", snapshot: data } : { kind: "loading" };
}

/** The input a refusal of `prepared.render` or `prepared.start` names, and what it says of it. */
export interface InputFault {
  name: string;
  message: string;
}

const NAMED = /^input "([A-Za-z_]\w*)": (.+)$/su;

/** `input "<name>": <why>` read apart; null for a message that names no input. */
export function inputFaultOf(message: string): InputFault | null {
  const m = NAMED.exec(message);
  const name = m?.[1];
  const why = m?.[2];
  return name === undefined || why === undefined ? null : { name, message: why };
}

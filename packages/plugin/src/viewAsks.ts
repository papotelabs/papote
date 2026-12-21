// What a view asks of the person through the shell, and what it hears of the workspace's
// conversations (wiki: Plugin runtime). Shared by the SDK, which checks before it sends, and the
// shell, which checks again (a worker is untrusted) and fills in the view's own workspace and
// plugin: a view never names them.
//
// - `proposeConversation`: a new conversation of the view's workspace for an agent, its task put in
//   the composer unsent, marked as proposed by the plugin; the shell opens it. Only within about a
//   second of the person's press in the view (`ACT_GESTURE_MS`), one proposal per press.
// - `notify`: a bell entry of kind `notify`, "<Plugin>: <title>", with an optional button that
//   opens a page of the view's workspace. No press needed; the core allows five a minute.
// - `onTurnEnd`: the end of each turn of the workspace's conversations. The shell tells only the
//   views that listen (`watch-turns`), so the others are not woken.

import type { TurnOutcome } from "../../../bindings/TurnOutcome.js";

export type { TurnOutcome };

/** The longest task a proposal carries, in characters (the core's limit). */
export const PROPOSE_TASK_MAX = 20_000;
/** The longest title of a proposal or a notification, in characters, on one line. */
export const ASK_TITLE_MAX = 120;
/** The longest text of a notification, in characters. */
export const NOTIFY_BODY_MAX = 2_000;
/** The longest label of a notification's button, in characters, on one line. */
export const NOTIFY_LABEL_MAX = 40;

/** What `proposeConversation` asks for. */
export interface ProposeOptions {
  /** The agent's name, as the workspace lists it (`assistant`, `<plugin>.<agent>`). */
  agent: string;
  /** The first message, put in the composer unsent: at most {@link PROPOSE_TASK_MAX} characters. */
  task: string;
  /** The conversation's title, one line; left out: made from the task. */
  title?: string;
  /** An absolute folder to work in: the workspace folder or one inside it. */
  workingFolder?: string;
}

/** What `proposeConversation` answers: the new conversation's id (`c_…`). */
export interface ProposeResult {
  conversation: string;
}

/** What `notify` raises. */
export interface NotifyOptions {
  /** One line, 1 to {@link ASK_TITLE_MAX} characters; the bell shows it after the plugin's name. */
  title: string;
  /** Plain text, at most {@link NOTIFY_BODY_MAX} characters. */
  body?: string;
  /**
   * One button: `label` (1 to {@link NOTIFY_LABEL_MAX} characters) and the page it opens, a page of
   * the view's own workspace: `papote:<route>` (what `workspaceLink` builds), an in-app address
   * `/w/<workspace>/…`, or a `show:` link.
   */
  action?: { label: string; route: string };
}

/** One turn that ended in the view's workspace. */
export interface TurnEnd {
  /** The conversation's id (`c_…`). */
  conversation: string;
  /** `completed` (the agent replied: the person's turn), `closed` (the agent ended the conversation), `stopped` (the person stopped it). */
  outcome: TurnOutcome;
}

/** The most conversations one `startConversations` asks for. */
export const START_MAX = 10;

/** One conversation `startConversations` asks for. */
export interface StartConversation {
  /** The agent's name, as the workspace lists it (`assistant`, `<plugin>.<agent>`). */
  agent: string;
  /** The first message, sent when the person starts: at most {@link PROPOSE_TASK_MAX} characters. */
  task: string;
  /** The conversation's title, one line; left out: made from the task. */
  title?: string;
}

/** A conversation that was started. */
export interface StartedConversation {
  /** Its id (`c_…`). */
  id: string;
  /** Its title. */
  title: string;
}

/** What `startConversations` answers once the person pressed Start: the conversations started, in the list's order. */
export interface StartResult {
  started: StartedConversation[];
}

/** Why `proposeConversation`, `notify` or `startConversations` was refused (`CallError.code`), beside the core's own numeric codes (-32602, -32001). */
export type ViewAskErrorCode =
  /** `startConversations`: the person pressed Cancel (or closed the card): nothing was started. */
  | "declined"
  /** A field of the wrong type or over its limit, checked before anything is sent. */
  | "invalid"
  /** `proposeConversation` not within the person's press, or a second one for one press. */
  | "no-gesture"
  /** The view is drawn in no workspace. */
  | "no-workspace";

/** The view asks the shell to propose a conversation; answered by a `result` of `id` whose value is a {@link ProposeResult}. */
export interface ProposeMessage extends ProposeOptions {
  t: "propose";
  id: number;
}

/** The view asks the shell to raise a notification; answered by a `result` of `id`. */
export interface NotifyMessage extends NotifyOptions {
  t: "notify";
  id: number;
}

/** The view asks the shell to show its go-ahead card for these conversations; answered by a `result` of `id` whose value is a {@link StartResult}. */
export interface StartMessage {
  t: "start";
  id: number;
  conversations: StartConversation[];
}

/** The view starts (`on: true`) or stops hearing the ends of turns; no answer. */
export interface WatchTurnsMessage {
  t: "watch-turns";
  on: boolean;
}

/** A turn of a conversation of the view's workspace ended; sent only while the view watches. */
export interface TurnEndedMessage extends TurnEnd {
  t: "turn-ended";
}

const TURN_OUTCOMES: readonly unknown[] = ["completed", "closed", "stopped"] satisfies TurnOutcome[];

/** Whether `value` is an outcome this contract knows. */
export function isTurnOutcome(value: unknown): value is TurnOutcome {
  return TURN_OUTCOMES.includes(value);
}

const oneLine = (text: string, max: number) => text.trim() !== "" && text.length <= max && !/[\r\n]/.test(text);

/** Why `options` cannot be proposed as given; null when it can. The core checks again. */
export function proposeProblem(options: unknown): string | null {
  if (typeof options !== "object" || options === null) return "proposeConversation: pass { agent, task }.";
  const { agent, task, title, workingFolder } = options as Record<string, unknown>;
  if (typeof agent !== "string" || agent.trim() === "") return "proposeConversation: `agent` must name an agent of the workspace.";
  if (typeof task !== "string" || task.trim() === "" || task.length > PROPOSE_TASK_MAX) return `proposeConversation: \`task\` must be a text of 1 to ${PROPOSE_TASK_MAX} characters.`;
  if (title !== undefined && (typeof title !== "string" || !oneLine(title, ASK_TITLE_MAX))) return `proposeConversation: \`title\` must be one line of 1 to ${ASK_TITLE_MAX} characters.`;
  if (workingFolder !== undefined && (typeof workingFolder !== "string" || workingFolder === "")) return "proposeConversation: `workingFolder` must be an absolute folder.";
  return null;
}

/** Why `conversations` cannot be started as given (1 to {@link START_MAX} entries, each checked as a proposal without a folder); null when they can. The core checks again. */
export function startProblem(conversations: unknown): string | null {
  if (!Array.isArray(conversations) || conversations.length < 1 || conversations.length > START_MAX) return `startConversations: pass a list of 1 to ${START_MAX} { agent, task, title? }.`;
  for (const [i, entry] of (conversations as unknown[]).entries()) {
    if (typeof entry === "object" && entry !== null && "workingFolder" in entry) return `startConversations: entry ${i} has a \`workingFolder\`: each conversation works in a folder of its own.`;
    const problem = proposeProblem(entry);
    if (problem !== null) return `entry ${i}: ${problem.replace("proposeConversation", "startConversations")}`;
  }
  return null;
}

/** Whether `error` is the person's Cancel of a `startConversations` card (`CallError.code === "declined"`). */
export function isDeclined(error: unknown): boolean {
  return typeof error === "object" && error !== null && (error as { code?: unknown }).code === "declined";
}

/** Why `options` cannot be raised as given; null when it can. The shell checks the button's route against the workspace. */
export function notifyProblem(options: unknown): string | null {
  if (typeof options !== "object" || options === null) return "notify: pass { title }.";
  const { title, body, action } = options as Record<string, unknown>;
  if (typeof title !== "string" || !oneLine(title, ASK_TITLE_MAX)) return `notify: \`title\` must be one line of 1 to ${ASK_TITLE_MAX} characters.`;
  if (body !== undefined && (typeof body !== "string" || body.length > NOTIFY_BODY_MAX)) return `notify: \`body\` must be a text of at most ${NOTIFY_BODY_MAX} characters.`;
  if (action === undefined) return null;
  if (typeof action !== "object" || action === null) return "notify: `action` must be { label, route }.";
  const { label, route } = action as Record<string, unknown>;
  if (typeof label !== "string" || !oneLine(label, NOTIFY_LABEL_MAX)) return `notify: \`action.label\` must be one line of 1 to ${NOTIFY_LABEL_MAX} characters.`;
  if (typeof route !== "string" || route === "") return "notify: `action.route` must be a page of the workspace (papote:…, /w/…, show:…).";
  return null;
}

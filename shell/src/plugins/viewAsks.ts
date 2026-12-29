// A view's asks of the person and its turn-end watch (packages/plugin/src/viewAsks.ts): read from
// what the worker posted (a worker is untrusted: every field checked again), then sent with the
// view's own workspace and plugin, never names the view gave. `propose` goes only within the
// person's press that reached the view (viewActs.ts), one per press; `notify` needs none, its
// button's `papote:` route made a route of the view's workspace. `watch-turns` lists the view for
// the `turn.ended` of its workspace (turnEnds.ts) until it says `on: false` or ends.

import { notifyProblem, proposeProblem, startProblem, type NotifyOptions, type ProposeOptions, type ProposeResult, type ShellMessage, type StartConversation, type StartResult, type TurnEnd } from "@papote/plugin";
import { isRecord } from "../api/json";
import { parseShow } from "../state/showLink";
import { statusLinkRoute } from "../state/statusLink";
import { isWorkspaceLink, workspaceLinkRoute } from "../state/workspaceLink";
import { VIEW_ACT_WORDS, ViewActRefusal, type ViewActs } from "./viewActs";

/** A notification as the shell sends it: its button's route made a link of the workspace. */
export interface NotifyAsk {
  title: string;
  body?: string;
  action?: { label: string; link: string };
}

/** What the asks need, bound to one view's workspace and plugin (state/viewAsks.ts). */
export interface ViewAskDeps {
  /** `conversation.propose`, then the new conversation opened. */
  propose: (ask: ProposeOptions) => Promise<ProposeResult>;
  /** `plugin.notify`. */
  notify: (ask: NotifyAsk) => Promise<void>;
  /** The go-ahead card for `conversations`, then `conversation.start` on Start; rejects with a `declined` {@link ViewActRefusal} on Cancel. */
  start: (conversations: StartConversation[], signal: AbortSignal) => Promise<StartResult>;
  /** Lists `heard` for the turn ends of the view's workspace; answers what stops. */
  watchTurns: (heard: (end: TurnEnd) => void) => () => void;
}

/** A worker's ask once read; `ask` is why it was refused when it did not read. */
export type ReadAsk =
  | { t: "propose"; id: number; ask: ProposeOptions | string }
  | { t: "notify"; id: number; ask: NotifyOptions | string }
  | { t: "start"; id: number; ask: StartConversation[] | string }
  | { t: "watch-turns"; on: boolean };

const isId = (id: unknown): id is number => typeof id === "number" && Number.isInteger(id);

/** Reads a `propose`, `notify` or `watch-turns`; null for any other message, or one without an id to answer. */
export function parseAsk(data: Record<string, unknown>): ReadAsk | null {
  switch (data.t) {
    case "propose": {
      if (!isId(data.id)) return null;
      return { t: "propose", id: data.id, ask: readPropose(data) };
    }
    case "notify": {
      if (!isId(data.id)) return null;
      const problem = notifyProblem(data);
      return { t: "notify", id: data.id, ask: problem ?? notifyOf(data) };
    }
    case "start": {
      if (!isId(data.id)) return null;
      const problem = startProblem(data.conversations);
      return { t: "start", id: data.id, ask: problem ?? startOf(data.conversations as Record<string, unknown>[]) };
    }
    case "watch-turns":
      return typeof data.on === "boolean" ? { t: "watch-turns", on: data.on } : null;
    default:
      return null;
  }
}

/** What a view proposes, checked (a worker's `propose` or a page view's `ctx.proposeConversation`); a string: why it was refused. */
export function readPropose(options: unknown): ProposeOptions | string {
  return proposeProblem(options) ?? proposeOf(options as Record<string, unknown>);
}

/** The fields of a checked `propose`, and only those: the server refuses any other. */
function proposeOf(data: Record<string, unknown>): ProposeOptions {
  const ask: ProposeOptions = { agent: String(data.agent), task: String(data.task) };
  if (typeof data.title === "string") ask.title = data.title;
  if (typeof data.workingFolder === "string") ask.workingFolder = data.workingFolder;
  return ask;
}

/** The fields of a checked `start` list, and only those. */
function startOf(list: Record<string, unknown>[]): StartConversation[] {
  return list.map((entry) => ({ agent: String(entry.agent), task: String(entry.task), ...(typeof entry.title === "string" ? { title: entry.title } : {}) }));
}

/** The fields of a checked `notify`, and only those. */
function notifyOf(data: Record<string, unknown>): NotifyOptions {
  const ask: NotifyOptions = { title: String(data.title) };
  if (typeof data.body === "string") ask.body = data.body;
  const action = data.action;
  if (isRecord(action)) ask.action = { label: String(action.label), route: String(action.route) };
  return ask;
}

/**
 * A notification button's route as a link of `workspace`: `papote:<route>` made `/w/<workspace>/…`,
 * an in-app route or a `show:` link as written (the core checks it stays in the workspace); null
 * for anything else.
 */
export function notifyLink(route: string, workspace: string): string | null {
  if (isWorkspaceLink(route)) return workspaceLinkRoute(route, workspace);
  return statusLinkRoute(route) ?? (parseShow(route) === null ? null : route);
}

/** Why a proposal outside the person's press is refused. */
export const PROPOSE_NO_GESTURE = "Papote proposes a conversation for a view only right after the person's own press in it, one per press.";

const refuse = (code: "invalid" | "no-workspace", message?: string) => new ViewActRefusal(code, message ?? VIEW_ACT_WORDS[code]);

/** One view's asks and its turn-end watch. */
export class ViewAsks {
  private unwatch: (() => void) | null = null;
  /** The starts waiting on the person: aborted when the view ends. */
  private readonly starts = new Set<AbortController>();
  private ended = false;

  constructor(
    private readonly deps: ViewAskDeps | null,
    private readonly acts: ViewActs,
    private readonly workspace: string | null,
    /** Posts to the view (the runtime's `post`: nothing once it ended). */
    private readonly post: (message: ShellMessage) => void,
  ) {}

  /** Answers a `propose`, a `notify` or a `start`: its value, or a {@link ViewActRefusal} / the server's failure. Checked at once, before any wait. */
  answer(message: Extract<ReadAsk, { t: "propose" | "notify" | "start" }>): Promise<unknown> {
    const { ask } = message;
    if (typeof ask === "string") return Promise.reject(refuse("invalid", ask));
    const deps = this.deps;
    const ws = this.workspace;
    if (deps === null || ws === null || ws === "") return Promise.reject(refuse("no-workspace"));
    // The card is the person's go-ahead: no press of theirs is needed to show it.
    if (message.t === "start") {
      if (this.ended) return Promise.reject(new ViewActRefusal("declined", VIEW_ACT_WORDS.declined));
      const control = new AbortController();
      this.starts.add(control);
      return deps.start(message.ask as StartConversation[], control.signal).finally(() => { this.starts.delete(control); });
    }
    if (message.t === "propose") {
      if (!this.acts.takeProposal()) return Promise.reject(new ViewActRefusal("no-gesture", PROPOSE_NO_GESTURE));
      return deps.propose(ask as ProposeOptions);
    }
    const note = ask as NotifyOptions;
    const sent: NotifyAsk = { title: note.title, ...(note.body === undefined ? {} : { body: note.body }) };
    if (note.action !== undefined) {
      const link = notifyLink(note.action.route, ws);
      if (link === null) return Promise.reject(refuse("invalid", `notify: \`action.route\` ${JSON.stringify(note.action.route.slice(0, 120))} is not a page of the workspace (papote:…, /w/…, show:…).`));
      sent.action = { label: note.action.label, link };
    }
    return deps.notify(sent).then(() => null);
  }

  /** `watch-turns`: listed for the workspace's turn ends while `on`; a repeat changes nothing. */
  watch(on: boolean): void {
    if (!on) {
      this.stopWatch();
      return;
    }
    if (this.unwatch !== null || this.deps === null || this.workspace === null) return;
    this.unwatch = this.deps.watchTurns((end) => { this.post({ t: "turn-ended", conversation: end.conversation, outcome: end.outcome }); });
  }

  /** The view ended: it hears no more turn ends, and its start cards (queued, open or being prepared) are withdrawn. */
  end(): void {
    this.ended = true;
    for (const control of [...this.starts]) control.abort();
    this.stopWatch();
  }

  private stopWatch(): void {
    const stop = this.unwatch;
    this.unwatch = null;
    stop?.();
  }
}

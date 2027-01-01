// A view's side of the worker↔shell contract (protocol.ts): it builds nodes, sends mutation
// records, calls the backend, and hears init (and its repeats), events, results, view events, pings and
// dispose. `createView` takes the worker's scope as a `Port`, so tests drive it with a fake.

import { ANNOUNCE_TEXT_MAX, ROOT_ID, SUGGEST_MAX, type AnnounceMessage, type CallProgress, type InitMessage, type NavigateMessage, type SuggestItem, type ViewWorkspace, type MutationRecord, type WireNode, type WorkerMessage } from "../protocol.js";
import { pluginSettingsRoute } from "../links.js";
import { COPY_TEXT_MAX_BYTES, copyTextBytes, httpsHref } from "../hostActs.js";
import { createUnsavedAsks } from "./unsavedAsks.js";
import { createAsks } from "./asks.js";
import { createAutomationCalls } from "./automation.js";
import { environmentOf, environmentUpdate } from "./environment.js";
import { createInitHold } from "./initHold.js";
import { createViewState } from "./state.js";
import { createRecentFailures } from "./recentFailures.js";
import { createToasts } from "./toasts.js";
import { CallError, type CallOptions, type ElementNode, type EnvironmentChange, type Parent, type Port, type View, type ViewEnvironment } from "./viewTypes.js";

export {
  CallError,
  type CallOptions,
  type Child,
  type ElementNode,
  type EnvironmentChange,
  type AnnounceOptions,
  type EventHandlers,
  type FailOptions,
  type NavigateOptions,
  type Parent,
  type Port,
  type StartedOptions,
  type ToastOptions,
  type View,
  type ViewEnvironment,
} from "./viewTypes.js";

/**
 * A view on `port`. It answers pings itself. What `onInit`, `onDispose`, an event, a view event or an environment handler
 * throws (or rejects with) fails the view, as an uncaught error in a worker would.
 */
export function createView(port: Port): View {
  let lastId = 0;
  const newId = () => `n${++lastId}`;
  /** Event handlers by node id. */
  const handlers = new Map<string, Map<string, (payload: unknown, seq: number | undefined) => unknown>>();
  /** Children by element id, as the records built so far leave them: to drop the handlers of what is removed. */
  const kids = new Map<string, WireNode[]>([[ROOT_ID, []]]);
  /** Nodes sent away by `remove`, with their subtrees: no record may name them again. */
  const removed = new WeakSet<WireNode>();
  /** Nodes given a parent (by `el`'s children or `insert`): one node is in one place only. */
  const placed = new WeakSet<WireNode>();
  /** Per node: the `seq` of the latest `input` or `select` it has had, to stamp a `value` or `selected` the view sets. */
  const seen = new Map<string, number>();
  let lastCall = 0;
  /** Calls waiting for their `result`, by id; `progress`: the `onProgress` of one that asked for it. */
  const waiting = new Map<number, { resolve: (value: unknown) => void; reject: (error: CallError) => void; progress?: (p: CallProgress) => unknown }>();
  let init: InitMessage | null = null;
  let onInit: ((context: Record<string, unknown>, init: InitMessage) => unknown) | null = null;
  const disposers: (() => unknown)[] = [];
  /** What runs when the shell says the window is being hidden (`flush`). */
  const flushHandlers: (() => unknown)[] = [];
  /** View-event handlers by event name, in the order added. */
  const viewEvents = new Map<string, ((data: unknown) => unknown)[]>();
  const environmentHandlers: ((environment: ViewEnvironment, changed: readonly EnvironmentChange[]) => unknown)[] = [];
  const contextHandlers: ((context: Record<string, unknown>) => unknown)[] = [];
  const visibilityHandlers: ((visible: boolean) => unknown)[] = [];
  const focusHandlers: (() => unknown)[] = [];
  /** Whether the view is shown, as the shell last said (`hidden`, `visible`). */
  let shown = true;
  let context: Record<string, unknown> | null = null;
  let failed = false;
  let disposed = false;

  // The scope's `postMessage` as it is when the view is made: a view talks to the scope it was made
  // in for its whole life, so a stand-in shell a test installs later never hears an older view.
  const send = port.postMessage.bind(port);
  const post = (message: WorkerMessage) => { send(message); };

  function failView(message: string): void {
    if (failed) return;
    failed = true;
    post({ t: "error", code: "exception", message });
  }

  /** Runs author code; a throw or a rejection fails the view. */
  function guard(fn: () => unknown): void {
    const reason = (e: unknown) => (e instanceof Error ? e.message : String(e));
    try {
      const out = fn();
      if (out instanceof Promise) out.catch((e: unknown) => { failView(reason(e)); });
    } catch (e) {
      failView(reason(e));
    }
  }

  /** What the shell says of the view's surroundings waits while `onInit` awaits before the first `send` (initHold.ts). */
  const hold = createInitHold({ take: (tag, data) => { incoming.get(tag)?.(data); }, disposed: () => disposed });

  /**
   * Sends a message the shell answers with a `result` of its id, as a `call`'s (`config`,
   * `open-external`, `copy-text`, `propose`, `notify`, `automation`); resolves with its value when `keep`.
   * With `last`, a message sent once disposed still goes (the shell keeps a `state-set` during its
   * grace) and resolves at once: no answer will come.
   */
  function request<T = void>(make: (id: number) => WorkerMessage, keep = false, last = false): Promise<T> {
    if (disposed && last) post(make(++lastCall));
    if (disposed) return last ? Promise.resolve(undefined as T) : Promise.reject(new CallError("disposed", DISPOSED));
    const id = ++lastCall;
    return new Promise<T>((resolve, reject) => {
      waiting.set(id, { resolve: (value) => { resolve((keep ? value : undefined) as T); }, reject });
      post(make(id));
    });
  }

  const asks = createAsks({ request: (make) => request<unknown>(make, true), post, guard });
  const automation = createAutomationCalls((make) => request<unknown>(make, true));
  const unsaved = createUnsavedAsks((make) => request<unknown>(make, true));
  /** The backend calls that just failed: the cause of a failure toast told without one. */
  const failures = createRecentFailures();
  const toasts = createToasts({ post, guard, notify: (options) => asks.notify(options), recentCause: (text) => failures.causeFor(text) });

  /** At dispose, no answer will come: every call still waiting rejects. */
  function settleCalls(): void {
    const pending = [...waiting.values()];
    waiting.clear();
    for (const w of pending) w.reject(new CallError("disposed", DISPOSED));
  }

  function forget(node: WireNode): void {
    for (const child of kids.get(node.id) ?? []) forget(child);
    kids.delete(node.id);
    handlers.delete(node.id);
    seen.delete(node.id);
    removed.add(node);
  }

  /** Throws when `node` was removed: the shell no longer holds it, and its handlers are gone. */
  function live(node: WireNode, what: string): void {
    if (!removed.has(node)) return;
    const name = node.kind === "element" ? node.tag : "text";
    throw new Error(`${what}: ${name} ${node.id} was removed; a removed node cannot be used or inserted again, build a new one`);
  }

  /** Gives `node` a parent; throws when it was removed, or already has one (the shell would hold it twice). */
  function place(node: WireNode, what: string): void {
    live(node, what);
    if (placed.has(node)) {
      const name = node.kind === "element" ? node.tag : "text";
      throw new Error(`${what}: ${name} ${node.id} is already in the view; a node is in one place only, build another`);
    }
    placed.add(node);
  }

  function liveParent(parent: Parent, what: string): void {
    if (typeof parent !== "string") live(parent, what);
  }

  /** A repeated `init`: keeps what changed of size, theme, locale and worktree, and tells the handlers. */
  function update(current: InitMessage, next: Record<string, unknown>): void {
    const { updated, changed } = environmentUpdate(current, next);
    if (changed.length === 0) return;
    init = updated;
    const environment = environmentOf(updated);
    for (const fn of environmentHandlers) guard(() => fn(environment, changed));
  }

  const idOf = (parent: Parent) => (typeof parent === "string" ? parent : parent.id);

  type Incoming = Record<string, unknown>;

  function onInitMessage(data: Incoming): void {
    if (init) {
      // A repeat: the slot was resized, or the theme or the locale changed.
      if (!disposed) update(init, data);
      return;
    }
    init = data as unknown as InitMessage;
    context = init.context;
    const start = onInit;
    const first = init;
    if (start) guard(() => hold.run(() => start(first.context, first)));
  }

  function onEventMessage(data: Incoming): void {
    const { node, name, payload, seq } = data as { node: string; name: string; payload: unknown; seq?: number };
    if (seq !== undefined && seq > (seen.get(node) ?? 0)) seen.set(node, seq);
    const fn = handlers.get(node)?.get(name);
    if (fn) guard(() => fn(payload ?? null, seq));
  }

  function onResultMessage(data: Incoming): void {
    const result = data as { id: number; ok: boolean; value?: unknown; error?: { code?: number | string; message?: string; data?: unknown } };
    const w = waiting.get(result.id);
    waiting.delete(result.id);
    if (!w) return;
    if (result.ok) w.resolve(result.value);
    else w.reject(new CallError(result.error?.code ?? "error", result.error?.message ?? "The call failed.", errorData(result.error?.data)));
  }

  /** A progress report of a call still waiting that asked for it; any other is dropped. */
  function onCallProgressMessage(data: Incoming): void {
    const { id, progress, total, message } = data as { id?: unknown; progress?: unknown; total?: unknown; message?: unknown };
    const fn = typeof id === "number" && !disposed ? waiting.get(id)?.progress : undefined;
    if (!fn || !isAmount(progress)) return;
    const report: CallProgress = { progress };
    if (isAmount(total)) report.total = total;
    if (typeof message === "string") report.message = message;
    guard(() => fn(report));
  }

  /** "notice" is the old tag of a view event: an older shell still sends it. */
  function onViewEventMessage(data: Incoming): void {
    // The shell sends view events after `init`; one before it has no drawn view to reach.
    const { name, data: payload } = data as { name?: unknown; data?: unknown };
    if (!init || typeof name !== "string") return;
    for (const fn of viewEvents.get(name) ?? []) guard(() => fn(payload ?? null));
  }

  function onContextMessage(data: Incoming): void {
    const next = data.context;
    if (!init || disposed || typeof next !== "object" || next === null || Array.isArray(next)) return;
    const fresh = next as Record<string, unknown>;
    context = fresh;
    for (const fn of contextHandlers) guard(() => fn(fresh));
  }

  function onVisibilityMessage(next: boolean): void {
    if (!init || disposed || next === shown) return;
    shown = next;
    for (const fn of visibilityHandlers) guard(() => fn(next));
  }

  function onFocusMessage(): void {
    if (!init || disposed) return;
    for (const fn of focusHandlers) guard(() => fn());
  }

  function onDisposeMessage(): void {
    disposed = true;
    settleCalls();
    for (const fn of disposers.splice(0)) guard(fn);
  }

  function onErrorMessage(data: Incoming): void {
    const { code, message: text } = data as { code: string; message: string };
    // A refused record, command or `navigate` is a bug in the view; the rest of a batch was applied.
    console.error(`Papote refused ${code === "bad-navigate" ? "a navigate" : "a change"}: ${code}: ${text}`);
  }

  const incoming = new Map<string, (data: Incoming) => void>([
    ["init", onInitMessage],
    ["event", onEventMessage],
    ["result", onResultMessage],
    ["call-progress", onCallProgressMessage],
    ["view-event", onViewEventMessage],
    ["notice", onViewEventMessage],
    ["context", onContextMessage],
    ["hidden", () => { onVisibilityMessage(false); }],
    ["visible", () => { onVisibilityMessage(true); }],
    ["focus", onFocusMessage],
    ["flush", () => { if (init && !disposed) for (const fn of flushHandlers) guard(fn); }],
    ["toast-action", (data) => { toasts.pressed(data.id); }],
    ["turn-ended", (data) => { if (init && !disposed) asks.turnEnded(data); }],
    ["ping", () => { post({ t: "pong" }); }],
    ["dispose", onDisposeMessage],
    ["error", onErrorMessage],
  ]);

  port.addEventListener("message", ({ data }) => {
    if (typeof data !== "object" || data === null) return;
    const tag = (data as { t?: unknown }).t;
    if (typeof tag === "string" && !hold.keep(tag, data as Incoming)) incoming.get(tag)?.(data as Incoming);
  });

  const view: View = {
    text: (data) => ({ id: newId(), kind: "text", data: String(data) }),

    el(tag, props, children, on) {
      const nodes = (children ?? []).map((c) => (typeof c === "object" ? c : view.text(c)));
      for (const n of nodes) place(n, `el(${tag})`);
      const listened = on ? (Object.entries(on) as [string, ((payload: unknown, seq: number | undefined) => unknown) | undefined][]).filter(([, fn]) => fn !== undefined) : [];
      const node: ElementNode<typeof tag> = {
        id: newId(),
        kind: "element",
        tag,
        props: { ...props },
        events: listened.map(([name]) => name),
        children: nodes,
      };
      kids.set(node.id, [...nodes]);
      if (listened.length > 0) handlers.set(node.id, new Map(listened as [string, (payload: unknown, seq: number | undefined) => unknown][]));
      return node;
    },

    insert(parent, index, node) {
      liveParent(parent, "insert");
      place(node, "insert");
      kids.get(idOf(parent))?.splice(index, 0, node);
      return { op: "insert", parent: idOf(parent), index, node };
    },

    remove(parent, index) {
      liveParent(parent, "remove");
      const gone = kids.get(idOf(parent))?.splice(index, 1)[0];
      if (gone !== undefined) forget(gone);
      return { op: "remove", parent: idOf(parent), index };
    },

    setText(node, data) {
      live(node, "setText");
      return { op: "text", id: node.id, data: String(data) };
    },

    setProp(node, name, value, seq) {
      live(node, `setProp(${name})`);
      const record: MutationRecord = { op: "prop", id: node.id, name, value: value ?? null };
      // A `value` or `selected` set on the view's own initiative goes with the latest change it
      // has had: the shell shows it, unless the person changed the field or list since.
      const stamp = seq ?? (name === "value" || name === "selected" ? seen.get(node.id) : undefined);
      if (stamp !== undefined) record.seq = stamp;
      return record;
    },

    send(...records) {
      if (records.length === 0) return;
      post({ t: "mutations", records });
      hold.sent();
    },

    call<T>(handler: string, args: Record<string, unknown> = {}, options: CallOptions = {}): Promise<T> {
      if (disposed) return Promise.reject(new CallError("disposed", DISPOSED));
      const id = ++lastCall;
      const progress = options.onProgress;
      return new Promise<T>((resolve, reject) => {
        const failed = (error: CallError) => { failures.note(error); reject(error); };
        waiting.set(id, { resolve: (value) => { resolve(value as T); }, reject: failed, ...(progress ? { progress } : {}) });
        post(progress ? { t: "call", id, handler, args, progress: true } : { t: "call", id, handler, args });
      });
    },

    saveConfig(config) {
      return request((id) => ({ t: "config", id, config: { ...config } }));
    },

    openExternal(url) {
      const href = httpsHref(url);
      if (href === null) return Promise.reject(new CallError("not-https", "Only a well-formed https: address opens outside Papote."));
      return request((id) => ({ t: "open-external", id, url: href }));
    },

    copyText(text) {
      if (typeof text !== "string" || copyTextBytes(text) > COPY_TEXT_MAX_BYTES) {
        return Promise.reject(new CallError("too-large", `A copied text is at most ${COPY_TEXT_MAX_BYTES} bytes.`));
      }
      return request((id) => ({ t: "copy-text", id, text }));
    },

    proposeConversation: (options) => asks.propose(options),
    startConversations: (conversations) => asks.start(conversations),
    notify: (options) => asks.notify(options),
    onTurnEnd: (fn) => asks.onTurnEnd(fn),
    state: createViewState((make, last) => request<unknown>(make, true, last)),
    approveAutomation: (key, hash) => automation.approve(key, hash),
    runAutomation: (key, hash) => automation.run(key, hash),
    revokeAutomation: (key) => automation.revoke(key),
    unsavedDocuments: () => unsaved.list(),
    forgetUnsavedDocument: (doc) => unsaved.forget(doc),

    onInit(fn) {
      onInit = fn;
      // `init` may already have come, if the view registered late.
      const first = init;
      if (first) guard(() => hold.run(() => fn(first.context, first)));
    },

    onViewEvent(name, fn) {
      const list = viewEvents.get(name) ?? [];
      list.push(fn);
      viewEvents.set(name, list);
    },

    environment: () => (init ? environmentOf(init) : null),

    workspace: () => (init ? workspaceOf(init) : null),

    settingsRoute(key) {
      const ws = init ? workspaceOf(init) : null;
      const plugin = init?.plugin;
      return ws && typeof plugin === "string" && plugin !== "" ? pluginSettingsRoute(ws.slug, plugin, key) : null;
    },

    onEnvironmentChange(fn) {
      environmentHandlers.push(fn);
    },

    visible: () => shown,

    onVisibilityChange(fn) {
      visibilityHandlers.push(fn);
    },

    onFocus(fn) {
      focusHandlers.push(fn);
    },

    suggest(node, seq, items) {
      live(node, "suggest");
      // The shell keeps the first SUGGEST_MAX: the rest would only cost the message its bytes.
      const sent = items.slice(0, SUGGEST_MAX).map((i) => {
        const item: SuggestItem = { value: i.value };
        if (i.label !== undefined) item.label = i.label;
        if (i.detail !== undefined) item.detail = i.detail;
        return item;
      });
      post({ t: "suggest", node: node.id, seq, items: sent });
    },

    toast: (text, options) => toasts.toast(text, options),
    fail: (text, options) => toasts.fail(text, options),
    started: (text, options) => toasts.started(text, options),

    announce(text, options = {}) {
      const line = text.replace(/\s+/g, " ").trim().slice(0, ANNOUNCE_TEXT_MAX);
      if (line === "") return;
      const message: AnnounceMessage = { t: "announce", text: line };
      if (options.assertive === true) message.assertive = true;
      post(message);
    },

    onContext(fn) {
      contextHandlers.push(fn);
    },

    context: () => context,

    navigate(where) {
      const to = typeof where === "string" ? { route: where } : where;
      const message: NavigateMessage = { t: "navigate" };
      if (to.path !== undefined) message.path = [...to.path];
      if (to.query !== undefined) message.query = { ...to.query };
      if (to.route !== undefined) message.route = to.route;
      if (to.worktree !== undefined) message.worktree = to.worktree;
      if (to.replace !== undefined) message.replace = to.replace;
      post(message);
    },

    command(node, name, args) {
      live(node, `command(${name})`);
      const sent: Record<string, unknown> = { ...args };
      // An editor's `select` leaves the focus where it is unless the view asks (`focus: true`).
      if (node.tag === "ui-code-editor" && name === "select" && sent.focus === undefined) sent.focus = false;
      post({ t: "command", node: node.id, name, args: sent });
    },

    onFlush(fn) {
      flushHandlers.push(fn);
    },

    onDispose(fn) {
      disposers.push(fn);
    },

    failView,
  };
  return view;
}

/** What a call made at or after dispose rejects with. */
const DISPOSED = "The view was closed before the call was answered.";

/** A progress amount as the shell checked it: a finite number, at least 0. */
const isAmount = (value: unknown): value is number => typeof value === "number" && Number.isFinite(value) && value >= 0;

/** `init.workspace` when it has the shape the shell sends (a copy), else null. */
function workspaceOf(init: InitMessage): ViewWorkspace | null {
  const ws: unknown = init.workspace;
  if (typeof ws !== "object" || ws === null) return null;
  const { slug, name } = ws as { slug?: unknown; name?: unknown };
  return typeof slug === "string" && slug !== "" && typeof name === "string" ? { slug, name } : null;
}

/** A call error's `data` when it is a plain object; the shell already capped its size. */
function errorData(value: unknown): Readonly<Record<string, unknown>> | undefined {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : undefined;
}

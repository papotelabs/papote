// A view's side of the worker↔shell contract (protocol.ts): it builds nodes, sends mutation
// records, calls the backend, and hears init (and its repeats), events, results, view events, pings and
// dispose. `createView` takes the worker's scope as a `Port`, so tests drive it with a fake.

import { ANNOUNCE_TEXT_MAX, ROOT_ID, SUGGEST_MAX, type AnnounceMessage, type CallProgress, type InitMessage, type NavigateMessage, type SuggestItem, type ToastMessage, type ViewSize, type ViewWorkspace, type ThemeInfo, type MutationRecord, type WireNode, type WorkerMessage } from "../protocol.js";
import { pluginSettingsRoute } from "../links.js";
import { COPY_TEXT_MAX_BYTES, copyTextBytes, httpsHref } from "../hostActs.js";
import { createAsks } from "./asks.js";
import { createViewState } from "./state.js";
import { CallError, type CallOptions, type ElementNode, type EnvironmentChange, type Parent, type Port, type ToastOptions, type View, type ViewEnvironment } from "./viewTypes.js";

export {
  CallError,
  type CallOptions,
  type Child,
  type ElementNode,
  type EnvironmentChange,
  type AnnounceOptions,
  type EventHandlers,
  type NavigateOptions,
  type Parent,
  type Port,
  type ToastOptions,
  type View,
  type ViewEnvironment,
} from "./viewTypes.js";

/** Action callbacks kept at most: an older toast's action is long gone from the screen. */
const MAX_TOAST_ACTIONS = 20;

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
  /** View-event handlers by event name, in the order added. */
  const viewEvents = new Map<string, ((data: unknown) => unknown)[]>();
  const environmentHandlers: ((environment: ViewEnvironment, changed: readonly EnvironmentChange[]) => unknown)[] = [];
  const contextHandlers: ((context: Record<string, unknown>) => unknown)[] = [];
  const visibilityHandlers: ((visible: boolean) => unknown)[] = [];
  /** Whether the view is shown, as the shell last said (`hidden`, `visible`). */
  let shown = true;
  let context: Record<string, unknown> | null = null;
  let failed = false;
  let disposed = false;
  let lastToast = 0;
  /** Toast actions by toast id, oldest first. */
  const toastActions = new Map<string, () => unknown>();

  const post = (message: WorkerMessage) => { port.postMessage(message); };

  function fail(message: string): void {
    if (failed) return;
    failed = true;
    post({ t: "error", code: "exception", message });
  }

  /** Runs author code; a throw or a rejection fails the view. */
  function guard(fn: () => unknown): void {
    const reason = (e: unknown) => (e instanceof Error ? e.message : String(e));
    try {
      const out = fn();
      if (out instanceof Promise) out.catch((e: unknown) => { fail(reason(e)); });
    } catch (e) {
      fail(reason(e));
    }
  }

  /**
   * Sends a message the shell answers with a `result` of its id, as a `call`'s (`config`,
   * `open-external`, `copy-text`, `propose`, `notify`); resolves with its value when `keep`.
   */
  function request<T = void>(make: (id: number) => WorkerMessage, keep = false): Promise<T> {
    if (disposed) return Promise.reject(new CallError("disposed", DISPOSED));
    const id = ++lastCall;
    return new Promise<T>((resolve, reject) => {
      waiting.set(id, { resolve: (value) => { resolve((keep ? value : undefined) as T); }, reject });
      post(make(id));
    });
  }

  const asks = createAsks({ request: (make) => request<unknown>(make, true), post, guard });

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

  /** A repeated `init`: keeps what changed of size, theme and locale, and tells the handlers. */
  function update(current: InitMessage, next: { size?: unknown; theme?: unknown; locale?: unknown }): void {
    const updated: InitMessage = { ...current };
    const changed: EnvironmentChange[] = [];
    if (isSize(next.size) && next.size !== current.size) {
      updated.size = next.size;
      changed.push("size");
    }
    if (isTheme(next.theme) && !sameTheme(next.theme, current.theme)) {
      updated.theme = next.theme;
      changed.push("theme");
    }
    if (typeof next.locale === "string" && next.locale !== current.locale) {
      updated.locale = next.locale;
      changed.push("locale");
    }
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
    if (start) guard(() => start(first.context, first));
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

  function onToastActionMessage(data: Incoming): void {
    const { id } = data as { id?: unknown };
    if (typeof id !== "string") return;
    const run = toastActions.get(id);
    toastActions.delete(id);
    if (run) guard(run);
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
    ["toast-action", onToastActionMessage],
    ["turn-ended", (data) => { if (init && !disposed) asks.turnEnded(data); }],
    ["ping", () => { post({ t: "pong" }); }],
    ["dispose", onDisposeMessage],
    ["error", onErrorMessage],
  ]);

  port.addEventListener("message", ({ data }) => {
    if (typeof data !== "object" || data === null) return;
    const tag = (data as { t?: unknown }).t;
    if (typeof tag === "string") incoming.get(tag)?.(data as Incoming);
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
      if (records.length > 0) post({ t: "mutations", records });
    },

    call<T>(handler: string, args: Record<string, unknown> = {}, options: CallOptions = {}): Promise<T> {
      if (disposed) return Promise.reject(new CallError("disposed", DISPOSED));
      const id = ++lastCall;
      const progress = options.onProgress;
      return new Promise<T>((resolve, reject) => {
        waiting.set(id, { resolve: (value) => { resolve(value as T); }, reject, ...(progress ? { progress } : {}) });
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
    notify: (options) => asks.notify(options),
    onTurnEnd: (fn) => asks.onTurnEnd(fn),
    state: createViewState((make) => request<unknown>(make, true)),

    onInit(fn) {
      onInit = fn;
      // `init` may already have come, if the view registered late.
      const first = init;
      if (first) guard(() => fn(first.context, first));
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

    toast(text, options = {}) {
      const id = options.id ?? `toast-${++lastToast}`;
      const message: ToastMessage = { t: "toast", id, text };
      if (options.tone !== undefined) message.tone = options.tone;
      if (options.timeoutMs !== undefined) message.timeoutMs = options.timeoutMs;
      toastActions.delete(id);
      const action = toastAction(options.action);
      if (action) {
        message.action = action.open === undefined ? { label: action.label } : { label: action.label, open: action.open };
        if (action.run) toastActions.set(id, action.run);
        const oldest = toastActions.keys().next();
        if (toastActions.size > MAX_TOAST_ACTIONS && !oldest.done) toastActions.delete(oldest.value);
      }
      post(message);
      return id;
    },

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

    onDispose(fn) {
      disposers.push(fn);
    },

    fail,
  };
  return view;
}

/** What a call made at or after dispose rejects with. */
const DISPOSED = "The view was closed before the call was answered.";

const SIZES: readonly unknown[] = ["compact", "regular", "wide"] satisfies ViewSize[];
const isSize = (value: unknown): value is ViewSize => SIZES.includes(value);

function isTheme(value: unknown): value is ThemeInfo {
  if (typeof value !== "object" || value === null) return false;
  const theme = value as { mode?: unknown; tokens?: unknown };
  return (theme.mode === "light" || theme.mode === "dark") && typeof theme.tokens === "object" && theme.tokens !== null;
}

function sameTheme(a: ThemeInfo, b: ThemeInfo): boolean {
  if (a.mode !== b.mode) return false;
  const keys = Object.keys(a.tokens);
  return keys.length === Object.keys(b.tokens).length && keys.every((k) => a.tokens[k] === b.tokens[k]);
}

/** A progress amount as the shell checked it: a finite number, at least 0. */
const isAmount = (value: unknown): value is number => typeof value === "number" && Number.isFinite(value) && value >= 0;

const environmentOf = (init: InitMessage): ViewEnvironment => ({ size: init.size, theme: init.theme, locale: init.locale });

/** `init.workspace` when it has the shape the shell sends (a copy), else null. */
function workspaceOf(init: InitMessage): ViewWorkspace | null {
  const ws: unknown = init.workspace;
  if (typeof ws !== "object" || ws === null) return null;
  const { slug, name } = ws as { slug?: unknown; name?: unknown };
  return typeof slug === "string" && slug !== "" && typeof name === "string" ? { slug, name } : null;
}

/** A toast's action as sent: an `open` that is not `https:` is dropped with a warning; with neither `run` nor `open`, none. */
function toastAction(action: ToastOptions["action"]): { label: string; run?: () => unknown; open?: string } | null {
  if (!action) return null;
  const open = action.open === undefined ? null : httpsHref(action.open);
  if (action.open !== undefined && open === null) console.warn(`Papote: a toast action's open must be an https: address; dropped: ${action.open}`);
  if (!action.run && open === null) return null;
  return { label: action.label, ...(action.run ? { run: action.run } : {}), ...(open !== null ? { open } : {}) };
}

/** A call error's `data` when it is a plain object; the shell already capped its size. */
function errorData(value: unknown): Readonly<Record<string, unknown>> | undefined {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : undefined;
}

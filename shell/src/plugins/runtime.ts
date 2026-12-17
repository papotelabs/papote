// One running view: its Web Worker, its tree, the `call` relay to the core, the watchdog.
// The worker never sees the socket or the token: its only way out is a `call` by handler name,
// which the shell relays as `plugin.call` (wiki: Remote rendering, "Calls and errors").
// Everything the browser provides comes through `RuntimeDeps`, so tests drive it with fakes.

import { createSignal, type Accessor } from "solid-js";
import { Announcer } from "./announce";
import { ViewLimits } from "./limits";
import { resolveNavigate } from "./navigate";
import { callError, reasonOf } from "./runtimeErrors";
import { VIEW_API, parseWorkerMessage, type CallProgress, type NavigateMessage, type RefusalCode, type ShellMessage, type ToastMessage } from "./protocol";
import { ConfigRefusal, NOT_HOSTED, plainCopy, sameTheme } from "./runtimeShared";
import type { ViewEnvironment, ViewSetup, ViewState } from "./runtimeTypes";
import { SuggestionStore } from "./suggestions";
import { ViewTree } from "./tree";
import { ViewActRefusal, ViewActs, type ViewActDeps } from "./viewActs";
import { ViewAsks, type ViewAskDeps } from "./viewAsks";
import { answerAutomation, type ViewAutomationDeps } from "./viewAutomation";
import { answerState, type ViewStateDeps } from "./viewState";
import { PONG_TIMEOUT_MS, Watchdog } from "./watchdog";

/** What the runtime needs of a worker; the browser's `Worker` fits. */
export interface WorkerLike {
  postMessage(message: unknown): void;
  terminate(): void;
  onmessage: ((event: { data: unknown }) => void) | null;
  onerror: ((event: { message?: string }) => void) | null;
}

export interface RuntimeDeps {
  /** The view's module source (`plugin.view`). */
  load: () => Promise<string>;
  /** Starts a worker running `source`. */
  spawn: (source: string) => WorkerLike;
  /** Relays a `call` to the plugin's backend (`plugin.call`), answering its `value`; with `onProgress`, asks for its progress reports. */
  call: (handler: string, args: Record<string, unknown>, onProgress?: (report: CallProgress) => void) => Promise<unknown>;
  /** A repeating timer (the watchdog). */
  setTimer?: (fn: () => void, ms: number) => unknown;
  clearTimer?: (handle: unknown) => void;
  /** Shows the view's toast; `act` tells the view its action was pressed (none: no toasts). */
  toast?: (toast: ToastMessage, act: (() => void) | null) => void;
  /** The view ended: its toasts that wait on it go. */
  endToasts?: () => void;
  /** The view asked to change the address (checked, a `papote:` route made one in `workspace`; none: ignored). */
  navigate?: (message: NavigateMessage) => void;
  workspace?: string | null;
  /**
   * A hosted view asked its host to save its settings (`config`): resolves once saved; rejects
   * with a {@link ConfigRefusal} (none: refused, `no-host`).
   */
  config?: (config: Record<string, unknown>) => Promise<void>;
  /** What `open-external` and `copy-text` need: the plugin's grant (none: no grant, so no copy). */
  acts?: ViewActDeps;
  /** `propose`, `notify` and `watch-turns`, bound to the view's workspace and plugin (none: refused, `no-workspace`). */
  asks?: ViewAskDeps | null;
  /** `state-get` and `state-set`, bound to the view's workspace and plugin (none: refused, `no-workspace`). */
  viewState?: ViewStateDeps | null;
  /** `automation`: the server's three methods, bound to the view's workspace and plugin (none: refused, `no-workspace`). */
  automation?: ViewAutomationDeps | null;
  /** Runs `fn` once after `ms` (the dispose grace). */
  later?: (fn: () => void, ms: number) => void;
  now?: () => number;
}

/**
 * A rich widget drawn for a node (`ui-code-editor`, `ui-diff`, `ui-log`, `ui-terminal`): it takes the view's `command` messages.
 * Answers false for a name it does not know (refused with `bad-command`).
 */
export type CommandTarget = (name: string, args: Record<string, unknown>) => boolean;

/** The tags whose node takes commands; a command for one not drawn yet waits for it. */
const COMMAND_TAGS: ReadonlySet<string> = new Set(["ui-code-editor", "ui-diff", "ui-log", "ui-terminal", "ui-slot"]);
/** Commands kept per node while its widget is not drawn yet. */
const MAX_WAITING_COMMANDS = 32;

export type { ViewEnvironment, ViewSetup, ViewState } from "./runtimeTypes";

export { HIDDEN_PING_MS, PING_MS, PONG_TIMEOUT_MS } from "./watchdog";
/** How long a disposed worker has to clean up before it is stopped. */
export const DISPOSE_GRACE_MS = 1_000;
/** At most this many `navigate` a second, refused ones counted; the others are dropped unanswered (wiki: URL format). */
export const NAVIGATE_PER_SECOND = 10;

export class ViewRuntime {
  readonly tree = new ViewTree();
  readonly state: Accessor<ViewState>;
  private readonly setState: (state: ViewState) => void;
  private readonly deps: Required<RuntimeDeps>;
  private worker: WorkerLike | null = null;
  private readonly watchdog: Watchdog;
  private ended = false;
  /** Whether the view is shown (`setVisible`). */
  private shown = true;
  /** What the view suggests for its text fields (`suggest`). */
  readonly suggestions = new SuggestionStore();
  private readonly limits = new ViewLimits();
  /** The size class, theme and locale the view was last told (`setEnvironment` changes them). */
  private env: ViewEnvironment;
  /** The slot's context as last told (`setContext` changes it), and its JSON to compare. */
  private context: Record<string, unknown>;
  private contextJson: string;
  /** When the last `navigate` messages came, oldest first. */
  private navigations: number[] = [];
  /** The widgets drawn, by node id, and the commands that came before theirs was. */
  private readonly targets = new Map<string, CommandTarget>();
  private readonly waitingCommands = new Map<string, { name: string; args: Record<string, unknown> }[]>();
  /** What the view says to a screen reader (`announce`), paced; RemoteView reads it into its live regions. */
  readonly announcer: Announcer;
  /** The view's `open-external` and `copy-text`, allowed by the person's presses it was told. */
  private readonly acts: ViewActs;
  /** Its asks of the person (`propose`, `notify`) and its turn-end watch. */
  private readonly asks: ViewAsks;

  constructor(deps: RuntimeDeps, private readonly setup: ViewSetup) {
    this.deps = {
      setTimer: (fn, ms) => setInterval(fn, ms),
      clearTimer: (handle) => { clearInterval(handle as ReturnType<typeof setInterval>); },
      later: (fn, ms) => { setTimeout(fn, ms); },
      now: () => Date.now(),
      toast: () => undefined,
      endToasts: () => undefined,
      navigate: () => undefined,
      workspace: null,
      config: () => Promise.reject(new ConfigRefusal("no-host", NOT_HOSTED)),
      acts: { grant: () => undefined },
      asks: null,
      viewState: null,
      automation: null,
      ...deps,
    };
    this.acts = new ViewActs(this.deps.acts);
    this.asks = new ViewAsks(this.deps.asks, this.acts, this.deps.workspace, (m) => { this.post(m); });
    this.announcer = new Announcer({ now: this.deps.now, later: this.deps.later });
    const { setTimer, clearTimer, now } = this.deps;
    const timedOut = () => { this.fail(`The view stopped answering for ${PONG_TIMEOUT_MS / 1000} s.`); };
    this.watchdog = new Watchdog({ setTimer, clearTimer, now, timedOut, ping: () => { this.post({ t: "ping" }); } });
    const [state, setState] = createSignal<ViewState>({ kind: "loading" });
    this.state = state;
    this.setState = setState;
    this.env = {
      size: setup.size ?? "regular",
      theme: setup.theme ?? { mode: "light", tokens: {} },
      locale: setup.locale ?? "en",
      worktree: setup.worktree ?? null,
    };
    this.contextJson = JSON.stringify(setup.context);
    this.context = plainCopy(setup.context);
  }

  /**
   * The slot's context changed (a tab's address moved): sent as `context` while the view runs,
   * kept for its first `init` before. Nothing is sent when it is the same.
   */
  setContext(context: Record<string, unknown>): void {
    const json = JSON.stringify(context);
    if (json === this.contextJson) return;
    this.context = plainCopy(context);
    this.contextJson = json;
    if (this.state().kind === "running") this.post({ t: "context", context: this.context });
  }

  /** Fetches the module, starts the worker, sends `init`, starts the watchdog. */
  async start(): Promise<void> {
    let source: string;
    try {
      source = await this.deps.load();
    } catch (error) {
      this.fail(`The view could not be loaded: ${reasonOf(error)}`);
      return;
    }
    if (this.ended) return;
    let worker: WorkerLike;
    try {
      worker = this.deps.spawn(source);
    } catch (error) {
      this.fail(`The view could not start: ${reasonOf(error)}`);
      return;
    }
    this.worker = worker;
    worker.onmessage = (event) => { this.receive(event.data); };
    worker.onerror = (event) => { this.fail(`The view stopped on an error: ${event.message ?? "unknown error"}`); };
    this.setState({ kind: "running", drawn: false });
    this.post(this.initMessage());
    if (!this.shown) this.post({ t: "hidden" });
    this.watchdog.setShown(this.shown);
    this.watchdog.start();
  }

  /**
   * The slot changed size class, the person switched theme or language, or the address shows
   * another worktree (`?wt`): `init` is sent again with the new values (wiki: UI component
   * guidelines, Decided 2: a repeated `init`, not a message of its own). Nothing is sent when nothing changed; before the worker starts, the
   * values are only kept for its first `init`.
   */
  setEnvironment(next: Partial<ViewEnvironment>): void {
    const env = this.env;
    const size = next.size ?? env.size;
    const theme = next.theme && !sameTheme(next.theme, env.theme) ? next.theme : env.theme;
    const locale = next.locale ?? env.locale;
    const worktree = next.worktree === undefined ? env.worktree : next.worktree;
    if (size === env.size && theme === env.theme && locale === env.locale && worktree === env.worktree) return;
    this.env = { size, theme, locale, worktree };
    if (this.state().kind === "running") this.post(this.initMessage());
  }

  /** Shown or not (RemoteView watches its frame): `hidden`/`visible` while it runs, else kept for after `init`. */
  setVisible(visible: boolean): void {
    if (visible === this.shown) return;
    this.shown = visible;
    if (this.state().kind !== "running") return;
    this.watchdog.setShown(visible);
    this.post({ t: visible ? "visible" : "hidden" });
    if (visible) this.post({ t: "focus" });
  }

  /**
   * The slot is in front again (the window regained the focus while it shows): `focus` to a
   * running view that is shown. Shown again after being hidden tells `focus` too (`setVisible`).
   */
  focus(): void {
    if (!this.shown || this.state().kind !== "running") return;
    this.post({ t: "focus" });
  }

  /** The person acted on an element; sent only if the view listens to that event. */
  event(node: string, name: string, payload: unknown = null): void {
    if (!this.tree.listens(node, name)) return;
    this.post({ t: "event", node, name, payload: plainCopy(payload) });
  }

  /**
   * The person changed a list's selection: shown at once, then `select` sent (if listened to)
   * with the change's seq, so a `selected` the view sets for an older change is dropped. A
   * change the view does not hear of takes no seq: the view could never answer it.
   */
  select(node: string, selected: readonly string[], payload: Record<string, unknown>): void {
    if (!this.tree.listens(node, "select")) {
      this.tree.local(node, "selected", [...selected]);
      return;
    }
    const seq = this.tree.select(node, selected);
    this.post({ t: "event", node, name: "select", payload: { ...payload, selected: [...selected] }, seq });
  }

  /**
   * A rich widget is drawn for `node`: it gets the commands that waited for it, then each one
   * as it comes. Call the answer when the widget goes.
   */
  registerTarget(node: string, target: CommandTarget): () => void {
    this.targets.set(node, target);
    const waiting = this.waitingCommands.get(node) ?? [];
    this.waitingCommands.delete(node);
    for (const c of waiting) this.runCommand(node, c.name, c.args);
    return () => { if (this.targets.get(node) === target) this.targets.delete(node); };
  }

  /**
   * Calls a handler of the view's own plugin for a widget the view placed (the editor's
   * `<source>.open`): the same relay as the view's `call`, so only its own plugin is reached.
   */
  callBackend(handler: string, args: Record<string, unknown>): Promise<unknown> {
    return this.deps.call(handler, args);
  }

  /**
   * The person typed in a text field: shown at once, sent without waiting, with its seq. As for
   * a selection, an input the view does not hear of takes no seq.
   */
  input(node: string, value: string): void {
    if (!this.tree.listens(node, "input")) {
      this.tree.local(node, "value", value);
      return;
    }
    const seq = this.tree.input(node, value);
    this.post({ t: "event", node, name: "input", payload: { value }, seq });
  }

  /** A suggestion chosen: put in the field with a new seq, sent as `pick` (as `input` if `pick` is not listened to). */
  pick(node: string, value: string): void {
    this.suggestions.clear(node);
    if (!this.tree.listens(node, "pick")) {
      this.input(node, value);
      return;
    }
    const seq = this.tree.input(node, value);
    this.post({ t: "event", node, name: "pick", payload: { value }, seq });
  }

  /**
   * The plugin's backend told its views something (`plugin.event`): posted as `view-event` while the
   * view runs, dropped before its worker started and after it ended (wiki: Remote rendering,
   * "Notices: the backend tells a view something").
   */
  viewEvent(name: string, data: unknown): void {
    if (this.state().kind !== "running") return;
    this.post({ t: "view-event", name, data });
  }

  /** The view goes away: `dispose`, a short grace, then the worker is stopped. */
  dispose(): void {
    if (this.ended) return;
    this.end();
    const worker = this.worker;
    if (!worker) return;
    worker.onmessage = null;
    worker.onerror = null;
    try {
      worker.postMessage({ t: "dispose" } satisfies ShellMessage);
    } catch {
      // A worker that cannot take the message is stopped below all the same.
    }
    this.deps.later(() => { worker.terminate(); }, DISPOSE_GRACE_MS);
  }

  /** Stops the worker at once and shows why, in the view's slot. */
  fail(reason: string): void {
    if (this.ended) return;
    this.end();
    if (this.worker) {
      this.worker.onmessage = null;
      this.worker.onerror = null;
      this.worker.terminate();
    }
    this.setState({ kind: "failed", reason });
  }

  /** What ends with the view, however it ends: the watchdog, its toasts, its voice, its turn-end watch. */
  private end(): void {
    this.ended = true;
    this.watchdog.stop();
    this.deps.endToasts();
    this.announcer.stop();
    this.asks.end();
  }

  private receive(data: unknown): void {
    if (this.ended) return;
    // Before it is read: a message that breaks a limit is never applied (row 115).
    const breach = this.limits.check(data, this.deps.now());
    if (breach) {
      const reason = `The view was stopped (${breach.code}): ${breach.message}`;
      console.warn(`Papote: ${reason}`);
      this.fail(reason);
      return;
    }
    const message = parseWorkerMessage(data);
    if (!message) return;
    switch (message.t) {
      case "pong":
        this.watchdog.pong();
        return;
      case "error":
        this.fail(`The view failed: ${message.message}`);
        return;
      case "mutations":
        this.applyMutations(message.records);
        return;
      case "call":
        void this.relay(message.id, message.handler, message.args, message.progress === true);
        return;
      case "toast":
        this.deps.toast(message, this.acts.toastAct(message, (id) => { this.post({ t: "toast-action", id }); }));
        return;
      case "navigate":
      case "navigate-refused":
        this.navigate(message);
        return;
      case "command":
        this.command(message.node, message.name, message.args);
        return;
      case "config":
        void this.answer(message.id, () => this.deps.config(message.config));
        return;
      case "open-external":
        void this.answer(message.id, () => this.acts.openExternal(message.url));
        return;
      case "copy-text":
        void this.answer(message.id, () => this.acts.copyText(message.text));
        return;
      case "propose":
      case "notify":
        void this.answer(message.id, () => this.asks.answer(message));
        return;
      case "watch-turns":
        this.asks.watch(message.on);
        return;
      case "state-get":
      case "state-set":
        void this.answer(message.id, () => answerState(message, this.deps.viewState));
        return;
      case "automation":
        void this.answer(message.id, () => answerAutomation(message, this.deps.automation, this.acts));
        return;
      case "announce":
        this.announcer.say(message.text, message.assertive === true);
        return;
      case "suggest":
        this.suggest(message);
        return;
    }
  }

  /** A `mutations` batch applied; each record that did not fit is told back to the worker. */
  private applyMutations(records: unknown[]): void {
    for (const r of this.tree.apply(records)) {
      this.post({ t: "error", code: r.code, node: r.node, message: r.message });
    }
    // A node removed before it was drawn never takes its commands: they go with it.
    for (const node of this.waitingCommands.keys()) {
      if (this.tree.nodes[node] === undefined) this.waitingCommands.delete(node);
    }
    const s = this.state();
    if (s.kind === "running" && !s.drawn) this.setState({ kind: "running", drawn: true });
  }

  /** A `navigate` (or one refused when read), at most {@link NAVIGATE_PER_SECOND} a second. */
  private navigate(message: Extract<ReturnType<typeof parseWorkerMessage>, { t: "navigate" | "navigate-refused" }>): void {
    const now = this.deps.now();
    this.navigations = this.navigations.filter((at) => now - at < 1000);
    if (this.navigations.length >= NAVIGATE_PER_SECOND) return;
    this.navigations.push(now);
    const move = message.t === "navigate" ? resolveNavigate(message, this.deps.workspace) : message;
    if (move.t === "navigate") this.deps.navigate(move);
    else this.post({ t: "error", code: "bad-navigate", node: null, message: move.message });
  }

  /** Suggestions: only for a text field, and only the answer to its latest input (wiki: Remote rendering, Text fields, 5). */
  private suggest(message: Extract<ReturnType<typeof parseWorkerMessage>, { t: "suggest" }>): void {
    const field = this.tree.nodes[message.node];
    if (field?.kind !== "element" || field.tag !== "ui-text-field" || message.seq !== this.tree.inputSeqOf(message.node)) return;
    this.suggestions.offer(message.node, message.items);
  }

  private command(node: string, name: string, args: Record<string, unknown>): void {
    const el = this.tree.nodes[node];
    if (el?.kind !== "element" || !COMMAND_TAGS.has(el.tag)) {
      this.refuse(node, "bad-command", `Node ${node} takes no commands.`);
      return;
    }
    if (this.targets.has(node)) {
      this.runCommand(node, name, args);
      return;
    }
    const waiting = this.waitingCommands.get(node) ?? [];
    if (waiting.length < MAX_WAITING_COMMANDS) waiting.push({ name, args });
    this.waitingCommands.set(node, waiting);
  }

  private runCommand(node: string, name: string, args: Record<string, unknown>): void {
    const target = this.targets.get(node);
    if (target && !target(name, args)) this.refuse(node, "bad-command", `Unknown command ${name}.`);
  }

  /** Tells the view the shell refused what `node` asked for: a command, or a part's check as it drew it (`bad-frame`). */
  refuse(node: string, code: RefusalCode, message: string): void {
    this.post({ t: "error", code, node, message });
  }

  private async relay(id: number, handler: string, args: Record<string, unknown>, progress: boolean): Promise<void> {
    let answer: ShellMessage;
    try {
      const onProgress = progress ? (report: CallProgress) => { this.post({ t: "call-progress", id, ...report }); } : undefined;
      answer = { t: "result", id, ok: true, value: await this.deps.call(handler, args, onProgress) };
    } catch (error) {
      answer = { t: "result", id, ok: false, error: callError(error) };
    }
    this.post(answer);
  }

  /** Answers a `config`, an `open-external`, a `copy-text`, a `propose` or a `notify` as a `call` is answered: a `result` of its id. */
  private async answer(id: number, work: () => Promise<unknown>): Promise<void> {
    let answer: ShellMessage;
    try {
      answer = { t: "result", id, ok: true, value: (await work()) ?? null };
    } catch (error) {
      const refused = error instanceof ConfigRefusal || error instanceof ViewActRefusal;
      answer = { t: "result", id, ok: false, error: refused ? { code: error.code, message: error.message } : callError(error) };
    }
    this.post(answer);
  }

  private initMessage(): ShellMessage {
    return {
      t: "init",
      api: VIEW_API,
      slot: this.setup.slot,
      context: this.context,
      theme: this.env.theme,
      locale: this.env.locale,
      size: this.env.size,
      worktree: this.env.worktree,
      ...(this.setup.workspace ? { workspace: { ...this.setup.workspace } } : {}),
      ...(this.setup.plugin ? { plugin: this.setup.plugin } : {}),
    };
  }

  private post(message: ShellMessage): void {
    if (this.ended || !this.worker) return;
    if (message.t === "event" || message.t === "toast-action") this.acts.note();
    try {
      this.worker.postMessage(message);
    } catch (error) {
      // A message the worker cannot take (a DataCloneError) is a failed view, not a silent one.
      this.fail(`The view could not be messaged: ${reasonOf(error)}`);
    }
  }
}

export { ConfigRefusal, NOT_HOSTED, callError, plainCopy, sameTheme };

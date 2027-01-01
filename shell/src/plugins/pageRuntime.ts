// One running page view: a power plugin's `"runtime": "page"` module, imported into Papote's own
// window from a Blob URL and mounted into a host element of its own (wiki: Plugin sandbox › The page runtime).
// Unlike a worker view it draws with the DOM itself and has every web API; Papote only keeps its
// failures in its slot: a throw or rejection of `mount`, a `ctx.on` callback that throws, or a
// window `error` / `unhandledrejection` whose file or stack names the module's Blob URL. Then the
// slot shows the same failure line, with Reload, as a worker view's.
// `ctx.proposeConversation` is a worker view's `proposeConversation`, checked and sent by the same
// ViewActs and ViewAsks: only the press is heard differently, by capture listeners on the host and
// on its shadow root, as no message to the view passes through here.
// Everything the browser provides comes through `PageDeps`, so tests drive it with fakes.

import type { PageContext, PageEnvironment, PageEvent, PageEventPayloads, PageFrameOptions, PageModule, PageNavigate, PageToast, PapoteHost } from "@papote/plugin/page";
import { CallError, stateGetProblem, stateSetProblem, type ProposeResult, type ViewStateStore } from "@papote/plugin";
import { createSignal, type Accessor } from "solid-js";
import { isRecord } from "../api/patch";
import { parseNavigate, resolveNavigate } from "./navigate";
import { VIEW_API, parseToast, type NavigateMessage, type ToastMessage } from "./protocol";
import { NAVIGATE_PER_SECOND, plainCopy, type ViewEnvironment, type ViewSetup, type ViewState } from "./runtime";
import { callError, reasonOf } from "./runtimeErrors";
import { changedEnvironment, initialEnvironment } from "./runtimeShared";
import { PERSON_EVENTS, ViewActRefusal, ViewActs, type ViewActDeps } from "./viewActs";
import { ViewAsks, readPropose, type ViewAskDeps } from "./viewAsks";
import { answerState, type ReadState, type ViewStateDeps } from "./viewState";

/** A window error as the page runtime reads it: where it came from, if the browser says. */
export interface WindowError {
  message: string;
  /** `ErrorEvent.filename`. */
  filename?: string;
  /** The thrown error's or the rejection reason's stack. */
  stack?: string;
}

export interface PageDeps {
  /** The view's module source (`plugin.view`, the same cache as worker views). */
  load: () => Promise<string>;
  /** Makes a URL the module can be imported from (a Blob URL). */
  moduleUrl: (source: string) => string;
  /** Frees what `moduleUrl` made, when the view ends. */
  revokeUrl?: (url: string) => void;
  /** Imports the module at `url` (`import(url)`), answering its namespace. */
  importModule: (url: string) => Promise<unknown>;
  /** Relays a `call` to the plugin's backend (`plugin.call`), answering its `value`. */
  call: (handler: string, args: Record<string, unknown>) => Promise<unknown>;
  /** Shows the view's toast; `act` runs when its action is pressed (none: no toasts). */
  toast?: (toast: ToastMessage, act: (() => void) | null) => void;
  /** The view ended: its toasts that wait on it go. */
  endToasts?: () => void;
  /** The view asked to change the address (checked, a `papote:` route made one in `workspace`; none: ignored). */
  navigate?: (message: NavigateMessage) => void;
  workspace?: string | null;
  /** `ctx.proposeConversation`, bound to the view's workspace and plugin (none: refused, `no-workspace`). */
  asks?: ViewAskDeps | null;
  /** How the person's press is told (its clock, a test's trusted events); no grant is read. */
  acts?: ViewActDeps;
  /** The view's plugin id, in `ctx.plugin`. */
  plugin: string;
  /** Listens to the window's errors and unhandled rejections; answers what stops listening. */
  listenErrors?: (fn: (error: WindowError) => void) => () => void;
  /** Gives the host its root: an open shadow root. */
  attachShadow?: (host: HTMLElement) => ShadowRoot;
  /** Makes the element of a checked `ui-frame` (`ctx.frame`). */
  frame?: (options: PageFrameOptions) => HTMLElement;
  /** The host API, for the hooks the plugin declared (none: `ctx.papote` is absent). */
  papote?: PapoteHost;
  /**
   * For a `wrap` replacement: the element holding the shell's own view (`ctx.original`), put in
   * the host's light DOM, so a view with a shadow root places it with a `<slot>`.
   */
  original?: HTMLElement;
  /** For a component replacement: sends the node's event to the worker view that drew it (`ctx.emit`). */
  emit?: (name: string, payload: unknown) => void;
  /** `ctx.state`, the view's own store bound to its workspace and plugin (none: refused, `no-workspace`). */
  viewState?: ViewStateDeps | null;
  /** Where refused navigations and a failing cleanup are told; `console.warn` by default. */
  warn?: (message: string, detail?: unknown) => void;
  now?: () => number;
  document?: Document;
}

/** What a page view is mounted with, as a worker view's setup, and how its host is made. */
export interface PageSetup extends ViewSetup {
  /** Its own shadow root (the default), or the host itself (`"shadow": false`). */
  shadow?: boolean;
  /** `data-view` of the host: the view's path. */
  path?: string;
  /** The host's classes: what makes it fill its slot. */
  hostClass?: string;
}

/** Why a page view's ask was dropped: it went away first. */
const DISPOSED = "The view was closed before the call was answered.";

/** The tag of a page view's host element. */
export const PAGE_VIEW_TAG = "papote-view";

type Listeners = { [E in PageEvent]: Set<(payload: PageEventPayloads[E]) => void> };

export class PageRuntime {
  readonly state: Accessor<ViewState>;
  private readonly setState: (state: ViewState) => void;
  /** The element the view is mounted into: `<papote-view data-plugin data-view>`, a box that fills its slot. */
  readonly host: HTMLElement;
  private readonly deps: Required<Omit<PageDeps, "papote" | "original" | "emit">> & Pick<PageDeps, "papote" | "original" | "emit">;
  private readonly abort = new AbortController();
  private readonly acts: ViewActs;
  private readonly asks: ViewAsks;
  private ended = false;
  private url: string | null = null;
  private cleanup: (() => void) | null = null;
  private stopErrors: (() => void) | null = null;
  private shown = true;
  private env: ViewEnvironment;
  private context: Record<string, unknown>;
  private contextJson: string;
  private navigations: number[] = [];
  private readonly listeners: Listeners = { context: new Set(), environment: new Set(), visible: new Set(), hidden: new Set(), event: new Set() };

  constructor(deps: PageDeps, private readonly setup: PageSetup) {
    this.deps = {
      revokeUrl: () => undefined,
      toast: () => undefined,
      endToasts: () => undefined,
      navigate: () => undefined,
      workspace: null,
      asks: null,
      viewState: null,
      acts: { grant: () => undefined },
      listenErrors: () => () => undefined,
      attachShadow: (host) => host.attachShadow({ mode: "open" }),
      frame: () => { throw new Error("ctx.frame is not available here."); },
      warn: (message, detail) => { console.warn(message, detail); },
      now: () => Date.now(),
      document: globalThis.document,
      ...deps,
    };
    const [state, setState] = createSignal<ViewState>({ kind: "loading" });
    this.state = state;
    this.setState = setState;
    this.env = initialEnvironment(setup);
    this.contextJson = JSON.stringify(setup.context);
    this.context = plainCopy(setup.context);
    const host = this.deps.document.createElement(PAGE_VIEW_TAG);
    host.dataset.plugin = this.deps.plugin;
    if (setup.path !== undefined) host.dataset.view = setup.path;
    if (setup.hostClass) host.className = setup.hostClass;
    if (this.deps.original) host.append(this.deps.original);
    this.host = host;
    this.acts = new ViewActs({ plugin: this.deps.plugin, ...this.deps.acts });
    this.asks = new ViewAsks(this.deps.asks, this.acts, this.deps.workspace, () => undefined);
    this.listenPresses(host);
  }

  /**
   * Notes the person's presses inside the view, before its own handlers run (capture). On the host
   * for what crosses a shadow root, and on the root itself for what does not (`change`, `submit`).
   */
  private listenPresses(target: EventTarget): void {
    const options = { capture: true, signal: this.abort.signal };
    for (const type of PERSON_EVENTS) target.addEventListener(type, (e) => { this.acts.note(e); }, options);
  }

  /** Fetches the module, imports it, and mounts it into the host. */
  async start(): Promise<void> {
    let source: string;
    try {
      source = await this.deps.load();
    } catch (error) {
      this.fail(`The view could not be loaded: ${reasonOf(error)}`);
      return;
    }
    if (this.isEnded()) return;
    let url: string;
    try {
      url = this.deps.moduleUrl(source);
    } catch (error) {
      this.fail(`The view could not start: ${reasonOf(error)}`);
      return;
    }
    this.url = url;
    // From before the import: an error of the module's own top-level code counts too.
    this.stopErrors = this.deps.listenErrors((e) => { this.windowError(e); });
    let mod: unknown;
    try {
      mod = await this.deps.importModule(url);
    } catch (error) {
      this.fail(`The view could not start: ${reasonOf(error)}`);
      return;
    }
    if (this.isEnded()) return;
    const mount = isRecord(mod) && typeof mod.mount === "function" ? (mod.mount as PageModule["mount"]) : null;
    if (!mount) {
      this.fail("The view could not start: its module exports no mount function.");
      return;
    }
    let root: ShadowRoot | HTMLElement;
    try {
      root = this.setup.shadow === false ? this.host : this.deps.attachShadow(this.host);
      if (root !== this.host) this.listenPresses(root);
    } catch (error) {
      this.fail(`The view could not start: ${reasonOf(error)}`);
      return;
    }
    this.setState({ kind: "running", drawn: false });
    let answer: unknown;
    try {
      answer = await mount(root, this.makeContext());
    } catch (error) {
      this.fail(`The view failed: ${reasonOf(error)}`);
      return;
    }
    if (typeof answer === "function") this.keepCleanup(answer as () => void);
    if (this.isEnded()) return;
    this.setState({ kind: "running", drawn: true });
    if (!this.shown) this.emit("hidden", undefined);
  }

  /** Keeps what the module's mount answered to end it with; runs it at once when the view ended while it mounted. */
  private keepCleanup(cleanup: () => void): void {
    if (this.isEnded()) this.runCleanup(cleanup);
    else this.cleanup = cleanup;
  }

  /** Whether it was disposed or failed: read after each wait, as either may come meanwhile. */
  private isEnded(): boolean {
    return this.ended;
  }

  /** The slot's context changed: told as `context` while the view runs, kept for its `ctx` before. */
  setContext(context: Record<string, unknown>): void {
    const json = JSON.stringify(context);
    if (json === this.contextJson) return;
    this.context = plainCopy(context);
    this.contextJson = json;
    if (this.state().kind === "running") this.emit("context", this.context);
  }

  /** A new size class, theme, locale or worktree: told as `environment` while it runs; nothing when nothing changed. */
  setEnvironment(next: Partial<ViewEnvironment>): void {
    const changed = changedEnvironment(this.env, next);
    if (!changed) return;
    this.env = changed;
    if (this.state().kind === "running") this.emit("environment", this.environment());
  }

  /** Shown or not: `visible` / `hidden` while it runs, else kept for after `mount`. */
  setVisible(visible: boolean): void {
    if (visible === this.shown) return;
    this.shown = visible;
    if (this.state().kind === "running") this.emit(visible ? "visible" : "hidden", undefined);
  }

  /** The plugin's backend told its views something (`plugin.event`): `event` while it runs. */
  viewEvent(name: string, data: unknown): void {
    if (this.state().kind !== "running") return;
    this.emit("event", { name, data });
  }

  /** The view goes away: its cleanup runs, its signal is aborted, its host is removed. */
  dispose(): void {
    if (this.ended) return;
    this.end();
  }

  /** Ends the view at once and shows why, in its slot. */
  fail(reason: string): void {
    if (this.ended) return;
    this.end();
    this.setState({ kind: "failed", reason });
  }

  private end(): void {
    this.ended = true;
    this.stopErrors?.();
    this.stopErrors = null;
    for (const set of Object.values(this.listeners)) set.clear();
    const cleanup = this.cleanup;
    this.cleanup = null;
    if (cleanup) this.runCleanup(cleanup);
    this.abort.abort();
    this.asks.end();
    this.deps.endToasts();
    this.host.remove();
    if (this.url !== null) this.deps.revokeUrl(this.url);
  }

  private runCleanup(cleanup: () => void): void {
    try {
      cleanup();
    } catch (error) {
      this.deps.warn(`Papote: a view of ${this.deps.plugin} failed as it was cleaned up.`, error);
    }
  }

  /** A window error: the view's when its file or stack names the module's URL. */
  private windowError(error: WindowError): void {
    const url = this.url;
    if (this.ended || url === null) return;
    if (!(error.filename?.includes(url) || error.stack?.includes(url))) return;
    this.fail(`The view failed: ${error.message}`);
  }

  private environment(): PageEnvironment {
    return { size: this.env.size, theme: this.env.theme, locale: this.env.locale, worktree: this.env.worktree };
  }

  private emit<E extends PageEvent>(name: E, payload: PageEventPayloads[E]): void {
    // A copy: a callback may stop listening, or fail the view, while it runs.
    for (const fn of new Set(this.listeners[name])) {
      if (this.ended) return;
      // Read as answering anything: an async callback's rejection fails the view too.
      const listener: (payload: PageEventPayloads[E]) => unknown = fn;
      this.guard(() => listener(payload));
    }
  }

  /** Runs plugin code; a throw, or a promise it answers that rejects, fails the view. */
  private guard(fn: () => unknown): void {
    let answer: unknown;
    try {
      answer = fn();
    } catch (error) {
      this.fail(`The view failed: ${reasonOf(error)}`);
      return;
    }
    if (answer instanceof Promise) {
      answer.catch((error: unknown) => { this.fail(`The view failed: ${reasonOf(error)}`); });
    }
  }

  private navigate(to: PageNavigate): void {
    const now = this.deps.now();
    this.navigations = this.navigations.filter((at) => now - at < 1000);
    if (this.navigations.length >= NAVIGATE_PER_SECOND) return;
    this.navigations.push(now);
    const read = this.readNavigate(to);
    let move = read;
    if (read?.t === "navigate") move = resolveNavigate(read, this.deps.workspace);
    if (move?.t === "navigate") this.deps.navigate(move);
    else this.deps.warn(`Papote refused a navigate: bad-navigate: ${move?.message ?? "navigate: give a route or an object."}`);
  }

  /** What a navigate call asked for, read; null when it is neither a route nor an object. */
  private readNavigate(to: PageNavigate): ReturnType<typeof parseNavigate> | null {
    if (typeof to === "string") return parseNavigate({ route: to });
    return isRecord(to) ? parseNavigate(to) : null;
  }

  private toast(toast: PageToast): void {
    if (this.ended || !isRecord(toast)) return;
    const read = parseToast(toast);
    if (!read) return;
    const onAction = toast.onAction;
    const act = read.action && typeof onAction === "function" ? () => { if (!this.ended) this.guard(onAction); } : null;
    this.deps.toast(read, act);
  }

  /** A component replacement's event for its node: only text names, while the view runs; a payload that cannot be sent is told, not thrown. */
  private emitNode(name: unknown, payload: unknown): void {
    const emit = this.deps.emit;
    if (this.ended || !emit || typeof name !== "string" || name === "") return;
    try {
      emit(name, payload ?? null);
    } catch (error) {
      this.deps.warn(`Papote dropped an event of ${this.deps.plugin}'s component: ${reasonOf(error)}`);
    }
  }

  /**
   * `ctx.proposeConversation`: refused at once outside a press (ViewAsks checks before any wait),
   * else sent; a refusal or the core's failure as a `CallError`, `disposed` once the view went.
   */
  private async propose(options: unknown): Promise<ProposeResult> {
    if (this.ended) throw new CallError("disposed", DISPOSED);
    let value: unknown;
    try {
      value = await this.asks.answer({ t: "propose", id: 0, ask: readPropose(options) });
    } catch (error) {
      if (this.isEnded()) throw new CallError("disposed", DISPOSED);
      if (error instanceof ViewActRefusal) throw new CallError(error.code, error.message);
      const failure = callError(error);
      throw new CallError(failure.code, failure.message, failure.data);
    }
    if (this.isEnded()) throw new CallError("disposed", DISPOSED);
    return { conversation: (value as ProposeResult).conversation };
  }

  /**
   * `ctx.state`: the view's own store, as a worker view's `viewState` (the same checks, the same
   * `plugin.state.*` with the view's own workspace and plugin); `disposed` once the view went.
   */
  private makeState(): ViewStateStore {
    const ask = async (message: ReadState): Promise<unknown> => {
      if (this.ended) throw new CallError("disposed", DISPOSED);
      try {
        return await answerState(message, this.deps.viewState);
      } catch (error) {
        if (error instanceof ViewActRefusal) throw new CallError(error.code, error.message);
        const failure = callError(error);
        throw new CallError(failure.code, failure.message, failure.data);
      }
    };
    const read = async (keys: unknown): Promise<Record<string, unknown>> => {
      const got = await ask({ t: "state-get", id: 0, keys: Array.isArray(keys) ? keys.map(String) : undefined, problem: stateGetProblem(keys) });
      return isRecord(got) && isRecord(got.values) ? { ...got.values } : {};
    };
    return {
      get: async <T>(key: string) => (await read([key]))[key] as T | undefined,
      getAll: (keys) => read(keys),
      set: async (key, value) => {
        await ask({ t: "state-set", id: 0, key, value, problem: stateSetProblem(key, value) });
      },
    };
  }

  private makeContext(): PageContext {
    const ctx: Omit<PageContext, "context" | "theme" | "locale" | "size" | "worktree"> = {
      api: VIEW_API,
      slot: this.setup.slot,
      workspace: this.deps.workspace ?? "",
      ...(this.setup.workspace ? { workspaceName: this.setup.workspace.name } : {}),
      plugin: this.deps.plugin,
      call: (handler, args = {}) => this.deps.call(handler, args),
      toast: (toast) => { this.toast(toast); },
      navigate: (to) => { this.navigate(to); },
      on: (name, fn) => {
        if (this.ended || !Object.hasOwn(this.listeners, name) || typeof fn !== "function") return () => undefined;
        const set = this.listeners[name];
        set.add(fn);
        return () => { set.delete(fn); };
      },
      signal: this.abort.signal,
      frame: (options) => this.deps.frame(options),
      proposeConversation: (options) => this.propose(options),
      state: this.makeState(),
      ...(this.deps.papote ? { papote: this.deps.papote } : {}),
      ...(this.deps.original ? { original: this.deps.original } : {}),
      ...(this.deps.emit ? { emit: (name: string, payload?: unknown) => { this.emitNode(name, payload); } } : {}),
    };
    // Getters, read from the runtime (not the context object) each time.
    return Object.defineProperties(ctx, {
      context: { get: () => this.context, enumerable: true },
      theme: { get: () => this.env.theme, enumerable: true },
      locale: { get: () => this.env.locale, enumerable: true },
      size: { get: () => this.env.size, enumerable: true },
      worktree: { get: () => this.env.worktree, enumerable: true },
    }) as PageContext;
  }
}

// The types of a view's side of the contract (`View` and what it takes), apart from their
// implementation in view.ts, which re-exports them.

import type { AutomationApproved, AutomationRun } from "../automation.js";
import type { ComponentEvents, NodeProps, Tag } from "../components.js";
import type { CommandTag, WidgetCommands } from "../diff.js";
import type { Tone } from "../contract.js";
import type { NotifyOptions, ProposeOptions, ProposeResult, StartConversation, StartResult, TurnEnd } from "../viewAsks.js";
import type { ViewStateStore } from "../viewState.js";
import type { UnsavedDocument } from "../editor.js";
import { ROOT_ID, type CallProgress, type InitMessage, type NavigateMessage, type ThemeInfo, type ViewSize, type ViewWorkspace, type MutationRecord, type SuggestItem, type WireElement, type WireText, type WorkerMessage } from "../protocol.js";

/** What a view needs of its worker scope; a dedicated worker's `self` fits. */
export interface Port {
  postMessage(message: WorkerMessage): void;
  addEventListener(type: "message", listener: (event: { data: unknown }) => void): void;
}

/** An element built by {@link View.el}, typed by its tag. */
export type ElementNode<T extends Tag = Tag> = WireElement & { readonly tag: T };

/** A child: a node, or a string or number for a text node. */
export type Child = WireText | WireElement | string | number;

/** Where to insert or remove: an element, or the root's id. */
export type Parent = WireElement | typeof ROOT_ID;

/** Handlers of a component's events: each gets the payload, and for `input` its `seq`. */
export type EventHandlers<T extends Tag> = {
  [E in keyof ComponentEvents[T]]?: (payload: ComponentEvents[T][E], seq: number | undefined) => unknown;
};

/** How a toast looks and what its one action does (see {@link View.toast}). */
export interface ToastOptions {
  /**
   * Replaces the toast of that id if it is still shown, whichever view of the plugin showed it: an
   * id is the plugin's, so two views give one id only to the same message. A fresh id otherwise,
   * the view's own.
   */
  id?: string;
  tone?: Tone;
  /**
   * One button: `label` (**Undo**) and what pressing it does: `run`, and/or `open`, an `https:`
   * address the shell opens in the system's browser (the button shows its host, the whole address
   * on hover). An `open` that is not a well-formed `https:` address is dropped, with a console
   * warning; an action left with neither is not shown.
   */
  action?: { label: string; run?: () => unknown; open?: string };
  /** How long it stays; the shell's default otherwise (6 s, 10 s with an action or a cause, more for a long text). */
  timeoutMs?: number;
}

/** How a failure is told (see {@link View.fail}). */
export interface FailOptions {
  /**
   * The failure's own id (`"pulls-load"`): the same failure told again, as on each refresh of a
   * load that keeps failing, replaces its toast rather than adding one. So does the same failure
   * told by another view of the plugin (a tab and its pane on one read): one toast, whose action
   * is the last view's. A fresh id otherwise.
   */
  id?: string;
  /** The toast's one button, as a toast's: `{ label: "Retry", run }`. */
  action?: ToastOptions["action"];
  /**
   * Also raises a bell entry (`notify`), for a failure the person must still find later: a
   * background job, a load that keeps failing. Once for an `id` and its text (without an `id`, for
   * the text), until a `toast` or `started` of that `id` says it is over.
   */
  lasting?: boolean;
  /**
   * What was caught (an `Error`, its text): the failure has a cause to look into, and the shell
   * offers **Investigate** on the toast, handing it over. Left out, the toolkit gives the message
   * of the backend `call` that just failed in this view, when one plainly goes with the toast (its
   * text holds that message, or it failed within the last second; never a declined or cancelled
   * one), else the failure's own text. `null`: nothing to look into (a validation), no Investigate.
   * A `toast` with `tone: "danger"` carries the call that just failed too, but never its own text.
   */
  cause?: unknown;
}

/** How a start is told (see {@link View.started}). */
export interface StartedOptions {
  /** The run's own id: its end (a `toast` or a `fail` of that id) then replaces this toast. A fresh id otherwise. */
  id?: string;
}

/**
 * What a repeated `init` may change without remounting the view: the slot's size class, the
 * theme, the locale and the worktree shown. `api`, `slot` and `context` stay those of the first
 * `init`.
 */
export interface ViewEnvironment {
  readonly size: ViewSize;
  readonly theme: ThemeInfo;
  readonly locale: string;
  /** The worktree the address shows (`wt`, a slug of `.papote/work/`); `null`: the main checkout. */
  readonly worktree: string | null;
}

/** Which part of the environment changed. */
export type EnvironmentChange = keyof ViewEnvironment;

/** How {@link View.announce} is read: `assertive` interrupts the reader (an action failed). */
export interface AnnounceOptions {
  assertive?: boolean;
}

/** Where {@link View.navigate} goes: see {@link NavigateMessage}. */
export type NavigateOptions = Omit<NavigateMessage, "t">;

export { CallError } from "../callError.js";

/**
 * How {@link View.call} runs. `onProgress`: the call asks for the handler's progress (the backend's
 * `Outbox::progress`): each report runs `onProgress`, in order, all before the promise settles,
 * and gives the handler another 15 s from then, up to 10 minutes in all; without it a handler
 * has 15 s. Not run after the call settles or the view goes away; a throw in it fails the view.
 */
export interface CallOptions {
  onProgress?: (progress: CallProgress) => unknown;
}

export interface View {
  /** A text node; keep it to change its text with `setText`. */
  text(data: string | number): WireText;
  /** An element: a `ui-*` tag, its props, its children, and handlers of its events. */
  el<T extends Tag>(tag: T, props?: NodeProps<T>, children?: readonly Child[], on?: EventHandlers<T>): ElementNode<T>;
  /**
   * Inserts `node` (and its subtree) as child `index` of `parent`. A node sent away by
   * `remove` cannot come back: this throws for it (its handlers are gone, and the shell would get
   * it as first built, without what records changed since). Build a new node instead. A node
   * already in the view (a child given to `el`, or inserted before) throws too: one node is in
   * one place only.
   */
  insert(parent: Parent, index: number, node: WireText | WireElement): MutationRecord;
  /**
   * Removes child `index` of `parent` and everything under it, for good: the subtree's handlers
   * are dropped, and `insert`, `setText`, `setProp`, `command` (or `el` as a child) on any of
   * its nodes then throw. To show it again, build a new node.
   */
  remove(parent: Parent, index: number): MutationRecord;
  /** Sets a text node's text. Throws for a removed node. */
  setText(node: WireText, data: string | number): MutationRecord;
  /**
   * Sets one prop; `null` removes it. A text field's `value` and a list's `selected` carry a
   * `seq`: pass the one of the event you answer; left out, the latest `input` or `select` the
   * node has had is used, so the shell shows a value the view sets on its own unless the person
   * changed it since. Throws for a removed node.
   */
  setProp<T extends Tag, K extends keyof NodeProps<T> & string>(
    node: ElementNode<T>,
    name: K,
    value: NodeProps<T>[K] | null,
    seq?: number,
  ): MutationRecord;
  /** Sends records to the shell, in order, in one message: send one batch per update. */
  send(...records: MutationRecord[]): void;
  /**
   * Calls a handler of this plugin's backend. Resolves with its value (typed as you assert it),
   * rejects with a {@link CallError}: code `disposed` for a call still waiting when the view
   * goes away, or made after. With `options.onProgress`, see {@link CallOptions}.
   */
  call<T = unknown>(handler: string, args?: Record<string, unknown>, options?: CallOptions): Promise<T>;
  /**
   * In a view another plugin hosts (a Dashboard panel): asks the host to save `config` as this
   * view's settings, replacing them. Resolves once saved (the new settings then come back in the
   * context, `onContext`); rejects with a {@link CallError}: `no-host` (not hosted, or the host
   * keeps no settings), `timeout` (no answer in 15 s), `refused` (the host's reason, to show:
   * too large, the save failed), `disposed`. The config is plain JSON.
   */
  saveConfig(config: Record<string, unknown>): Promise<void>;
  /**
   * Runs `fn` when the shell is ready, with the slot's context: `{ tab }` in a tab, `{ id, kind,
   * data }` in a card, `{ id }` in a status item. Draw from there. `fn` may await first (its kept
   * values): until the view's first `send`, a change of environment, context, visibility or focus
   * waits, and its handlers hear it right after, in order (initHold.ts).
   */
  onInit(fn: (context: Record<string, unknown>, init: InitMessage) => unknown): void;
  /**
   * Runs `fn(data)` each time this plugin's backend sends the event `name` (`pushEvent`), from
   * `init` on; several handlers of one name all run, in the order added. Nothing is replayed:
   * read the current state with `call` in `onInit`. Check `data` before using it.
   */
  onViewEvent(name: string, fn: (data: unknown) => unknown): void;
  /** The size class, theme and locale as the shell last told them; `null` before `init`. */
  environment(): ViewEnvironment | null;
  /**
   * The workspace the view is drawn in (`init.workspace`: slug and name, as when the view
   * started); `null` before `init`, outside a workspace, or from a shell that does not send it.
   */
  workspace(): ViewWorkspace | null;
  /**
   * The route of this view's own plugin's settings page in its workspace,
   * `/settings/plugins/plugin/<plugin>?ws=<slug>`, with `#setting-<key>` for one setting (Settings
   * scrolls to it and rings it). For a `ui-link` `href` or `navigate`. `null` when `workspace()`
   * is, or the shell did not send `init.plugin`.
   */
  settingsRoute(key?: string): string | null;
  /**
   * Runs `fn(environment, changed)` each time a later `init` changes the size class, the theme
   * or the locale (the slot was resized, the person switched theme or language); not for the
   * first `init`, which `onInit` gets. The view keeps its nodes and state: change what depends on
   * them with records. Several handlers all run, in the order added; none after `dispose`.
   */
  onEnvironmentChange(fn: (environment: ViewEnvironment, changed: readonly EnvironmentChange[]) => unknown): void;
  /**
   * Whether the view is shown, as the shell last told (`hidden`, `visible`); `true` until it says
   * otherwise. Records sent while hidden are still applied.
   */
  visible(): boolean;
  /**
   * Runs `fn(visible)` each time the shell says the view stopped or started being shown (a card
   * scrolled out of sight, the window minimised). A hidden view may pause its own work (polling,
   * timers) and, back in view, send what changed. Several handlers all run, in the order added;
   * none after `dispose`.
   */
  onVisibilityChange(fn: (visible: boolean) => unknown): void;
  /**
   * Runs `fn()` each time the shell says the view's pane or tab is in front again (the person
   * switched back to it, or the window regained the focus while it shows): read again what may
   * have changed meanwhile. It can come twice in a row (shown, then window focus): debounce the
   * work. Several handlers all run, in the order added; none after `dispose`.
   */
  onFocus(fn: () => unknown): void;
  /**
   * Answers the text field's `input` of `seq` with suggestions, shown by the shell in a popup
   * under the field (at most 20; an empty list closes it). An answer for an older `seq` than the
   * field's latest is dropped by the shell. The person's choice comes back as the field's `pick`.
   */
  suggest(node: ElementNode<"ui-text-field">, seq: number, items: readonly SuggestItem[]): void;
  /**
   * Shows a toast in the window's corner the person chose for toasts (on a phone always at the
   * bottom, full width); answers its id. With `action`, the shell shows
   * one button and `action.run` runs when the person presses it (once; not after the toast is
   * gone). Giving the `id` of a toast still shown replaces it.
   */
  toast(text: string, options?: ToastOptions): string;
  /**
   * Tells the person something failed (a call that failed, a load that timed out, a save refused):
   * a toast in the danger tone, signed with the plugin's name; answers its id. A view never draws
   * a failure as text in its layout: it calls this, and the place that could not load shows a
   * neutral empty state. `options.id` replaces the toast of the same failure, `options.action` is
   * its one button (**Retry**). With `options.lasting`, a bell entry "<Plugin>: <text>" is raised
   * too, through {@link View.notify}, once for an id and its text however often the failure
   * repeats; a text over 120 characters is cut in the entry's title and whole in its body. The
   * bell's own refusal (five a minute, no workspace) is dropped: the toast was shown.
   */
  fail(text: string, options?: FailOptions): string;
  /**
   * Tells the person that what they launched runs on ("Scan started", "Fetching origin"): a toast
   * in the neutral tone; answers its id. With `options.id`, the toast of the run's end (a `toast`
   * or a `fail` of that id) replaces it.
   */
  started(text: string, options?: StartedOptions): string;
  /**
   * Says `text` to a screen reader, without showing it: the result of something the view did
   * for the person that the screen does not say by itself ("Runs moved to place 2"). Polite (read
   * when the reader is idle) unless `assertive`. One line, cut to 300 characters; at most one each
   * half second, a newer one replacing one still waiting. Not for what is shown anyway (a toast is
   * read already) nor for each step of a gesture the shell draws (an editable grid says its own).
   */
  announce(text: string, options?: AnnounceOptions): void;
  /**
   * Runs `fn(context)` each time the shell sends the slot's context again: in a tab, when the
   * address after it changes (a link, Back, Forward, or this view's own `navigate`); in a pane,
   * when the work area moves. Not for the first context, which `onInit` gets. Several handlers
   * all run, in the order added. Check the context before using it.
   */
  onContext(fn: (context: Record<string, unknown>) => unknown): void;
  /**
   * The slot's context as last told (`init`, then each `context`); `null` before `init`.
   */
  context(): Record<string, unknown> | null;
  /**
   * Changes the address. In a tab, `path` and `query` replace its part of the address (the
   * shell keeps its own parameters). `route` goes to another page: `papote:<route>`, a page of
   * the view's own workspace as `workspaceLink` builds it (`papote:files/src/a.rs?line=12`,
   * `papote:settings/plugins/plugin/<id>`), or `/…`, any in-app address; a string alone is a `route`
   * (`navigate(workspaceLink(["files", "a.rs"], { line: "12" }))`). `replace` adds no history
   * entry: use it for hints and scrolling, and push when the selection changes (another file).
   * The new context comes back through `onContext`. One the shell refuses (a `papote:` address
   * with a `.`, `..` or empty segment, a route leaving the app, `route` with `path`) moves
   * nothing and is answered with a `bad-navigate` error, logged to the console.
   */
  navigate(to: NavigateOptions | string): void;
  /**
   * Sends a command to a `ui-code-editor` (`reveal`, `find.open`, `save.run`, `rebase`…) or a
   * `ui-diff` (`next-hunk`…) the view placed. Fire and forget: what it does comes back as the
   * node's events. A command that moves the focus (`focus`, an editor's `select { focus: true }`) is
   * honoured only when the focus is already in the view, on nothing, or within about a second of
   * the person's own key or click in the view; otherwise it is ignored, so a view never takes the
   * person's typing from elsewhere.
   */
  command<T extends CommandTag, N extends keyof WidgetCommands[T] & string>(node: ElementNode<T>, name: N, args?: WidgetCommands[T][N]): void;
  /**
   * Opens `url`, an `https:` address: in the Browser plugin's tab when the workspace on screen has
   * it added, as any web link the person clicks, else in the system's browser (always, from a view
   * of the Browser plugin itself). Call it from an event handler: the
   * shell honours it only within about a second (`ACT_GESTURE_MS`) of the person's press or key
   * that reached this view as an event or a toast action, and opens one address per press.
   * Rejects with a {@link CallError}: `not-https` (checked before anything is sent), `no-gesture`,
   * `open-failed`, `disposed`. No grant is needed. A menu item or toast action may say `open`
   * instead, with no gesture rule: the shell opens it in the press itself.
   */
  openExternal(url: string): Promise<void>;
  /**
   * Puts `text` on the clipboard. Needs the plugin's grant `capability:clipboard.write` and,
   * as {@link View.openExternal}, the person's press within about a second. Rejects with a
   * {@link CallError}: `too-large` (over `COPY_TEXT_MAX_BYTES`, checked before anything is sent),
   * `not-granted`, `no-gesture`, `clipboard-failed`, `disposed`. Saying "Copied" is the view's
   * business (a `toast`).
   */
  copyText(text: string): Promise<void>;
  /**
   * Proposes a new conversation in the view's workspace for `agent`, its `task` put in the composer
   * unsent, marked "Proposed by <plugin>"; the shell opens it, and the person reviews the task and
   * presses Send (nothing is sent by itself). Call it from an event handler: as
   * {@link View.openExternal}, the shell honours it only within about a second of the person's press
   * in this view, one proposal per press. Resolves with the new conversation's id. Rejects with a
   * {@link CallError}: `invalid` (checked before anything is sent), `no-gesture`, `no-workspace`,
   * `disposed`, or the core's own code and words: -32602 (an agent the workspace lacks, the message
   * listing those it has), -32001 (a folder outside the workspace, more than ten a minute).
   */
  proposeConversation(options: ProposeOptions): Promise<ProposeResult>;
  /**
   * Raises a notification: a bell entry "<Plugin>: <title>", with a toast and a desktop
   * notification as the person's settings say, and an optional button opening `action.route`, a
   * page of the view's workspace (`papote:<route>`, `/w/<workspace>/…`, `show:…`). No press needed.
   * Rejects with a {@link CallError}: `invalid` (checked before anything is sent; a route that is
   * none of those forms too), `no-workspace`, `disposed`, or the core's own code and words: -32602
   * or -32001 (a link outside the workspace, more than five a minute).
   */
  notify(options: NotifyOptions): Promise<void>;
  /**
   * Asks to start 1 to 10 conversations that run at once. The shell (never the view) shows a modal
   * card, signed with the plugin's name, listing each agent, title and task; nothing starts until the
   * person presses Start. Resolves with `{ started: [{ id, title }] }`. Rejects with a
   * {@link CallError}: code `declined` when the person pressed Cancel or closed the card (test with
   * `isDeclined(error)`; nothing was started), `invalid` (checked before anything is sent; also a
   * second card of this view while one is open), `no-workspace`, `disposed`, or the core's own code
   * and words (-32602 for an agent the workspace lacks, -32001 for any other refusal). When Start
   * fails on the server after some conversations did start, the error's `data.started` lists them
   * (`{ id, title }[]`, as in the result); the card is closed and nothing is retried.
   */
  startConversations(conversations: readonly StartConversation[]): Promise<StartResult>;
  /**
   * Runs `handler({ conversation, outcome })` each time a turn of a conversation of the view's
   * workspace ends (`completed`, `closed` by the agent, `stopped` by the person); never for a turn
   * waiting on a card. From now on, nothing replayed. Answers what removes it; the shell sends turn
   * ends only to a view that has a handler. A throw fails the view, as in `onInit`.
   */
  onTurnEnd(handler: (end: TurnEnd) => unknown): () => void;
  /**
   * The view's own small store, kept by Papote for its plugin in its workspace across restarts.
   * Each method rejects with a {@link CallError}: `invalid` (a bad key or value, checked before
   * anything is sent), `no-workspace`, `disposed`, or the core's own code and words: -32602 (over a
   * limit: 200 keys, 256 KiB in all), -32001 (the plugin is no longer added to the workspace).
   */
  readonly state: ViewStateStore;
  /**
   * Approves the automation `key` of the view's plugin on this computer, as the panel showed it:
   * `hash` is its `AutomationState.hash` then. Call it from an event handler: as
   * {@link View.openExternal}, the shell honours it only within about a second of the person's
   * press in this view, one act per press, and sends `automation.approve` itself with the view's
   * own workspace and plugin. Resolves with the state now. Rejects with a {@link CallError}:
   * `invalid` (checked before anything is sent), `no-gesture`, `no-workspace`,
   * `changed-since-shown` (the automation is no longer the one shown: read its state again),
   * `disposed`, or the core's own code and words (-32001: no automation of that key).
   */
  approveAutomation(key: string, hash: string): Promise<AutomationApproved>;
  /**
   * Approves the automation as {@link View.approveAutomation} does, then starts a run unless one is
   * going (`started: false`): `automation.runNow`. The same press rule and the same rejections.
   */
  runAutomation(key: string, hash: string): Promise<AutomationRun>;
  /**
   * Turns the automation off on this computer (`automation.revoke`): its approval is removed, the
   * automation stays in the file. The same press rule; rejects as {@link View.approveAutomation},
   * but never with `changed-since-shown`.
   */
  revokeAutomation(key: string): Promise<void>;
  /**
   * The documents of this view's own workspace and plugin that hold unsaved edits: those the
   * shell's document store holds dirty (`loaded: true`) and those whose buffer was kept over a
   * reload or a restart and is not loaded yet (`loaded: false`), by `doc` id, with the file's `path`
   * when known; at most `UNSAVED_DOCUMENTS_MAX`. Never the text. The shell answers within about a
   * second, what it could not read left out (a view in a conversation's card gets none); never
   * rejects but with `disposed`, and an empty list past `UNSAVED_DOCUMENTS_WAIT_MS` (an older shell).
   */
  unsavedDocuments(): Promise<UnsavedDocument[]>;
  /**
   * Drops the view's own document `doc` and its unsaved edits, whether loaded or only kept over a
   * restart (a file gone from disk, whose editor never opens again): what `doc.close` does, for a
   * document no editor shows. The unsaved text is lost: ask the person first (Don't save). Refused,
   * silently, while an editor shows the document (send that node `doc.close`) and in a
   * conversation's card. Never rejects but with `disposed`; resolves past `UNSAVED_DOCUMENTS_WAIT_MS`.
   */
  forgetUnsavedDocument(doc: string): Promise<void>;
  /**
   * Runs `fn` each time the window is being hidden, and may be torn down without another word (a
   * reload, a quit): write now what waits (a debounced save). The view keeps running. Several
   * handlers all run, in the order added; none after `dispose`. `keptState()` flushes itself so.
   */
  onFlush(fn: () => unknown): void;
  /** Runs `fn` when the view goes away; the worker is stopped a second later. */
  onDispose(fn: () => unknown): void;
  /** Gives up: the shell stops the view and shows `message` with Reload. Named `fail` before that became the failure toast. */
  failView(message: string): void;
}


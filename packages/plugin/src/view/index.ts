// `@papote/plugin/view`: a plugin view, run by the shell in a Web Worker. It cannot touch the
// page: it describes a tree of `ui-*` components, the shell draws it and sends back the
// person's actions. Bundle the view into one module (plugin.json's `view` path).
//
//   const count = text("0");
//   onInit(() => send(insert(ROOT_ID, 0, el("ui-stack", { gap: 2 }, [
//     el("ui-button", { tone: "primary" }, ["Count"], { press: () => send(setText(count, ++n)) }),
//     el("ui-text", {}, [count]),
//   ]))));

import type { AutomationApproved, AutomationRun } from "../automation.js";
import type { NodeProps, Tag } from "../components.js";
import type { CommandTag, WidgetCommands } from "../diff.js";
import { createLogAppender, type LogAppender, type LogAppenderOptions } from "./logAppender.js";
import { askWith, type Outcome } from "./ask.js";
import { createBackground, type Background } from "./background.js";
import { createHost, type Host } from "./host.js";
import { workerView as view } from "./current.js";
import { createPoller, type Poller, type PollerOptions } from "./poller.js";
import type { InitMessage, MutationRecord, SuggestItem, ViewWorkspace, WireElement, WireText } from "../protocol.js";
import type { NotifyOptions, ProposeOptions, ProposeResult, StartConversation, StartResult, TurnEnd } from "../viewAsks.js";
import type { UnsavedDocument } from "../editor.js";
import {
  type CallOptions,
  type Child,
  type ElementNode,
  type EnvironmentChange,
  type EventHandlers,
  type AnnounceOptions,
  type FailOptions,
  type NavigateOptions,
  type Parent,
  type StartedOptions,
  type ToastOptions,
  type ViewEnvironment,
} from "./view.js";

export {
  CallError,
  createView,
  type CallOptions,
  type Child,
  type ElementNode,
  type EnvironmentChange,
  type ViewEnvironment,
  type EventHandlers,
  type AnnounceOptions,
  type FailOptions,
  type NavigateOptions,
  type Parent,
  type Port,
  type StartedOptions,
  type ToastOptions,
  type View,
} from "./view.js";
export * from "../protocol.js";
export type * from "../components.js";
export type * from "../list.js";
export type * from "../display.js";
export * from "../chart.js";
export * from "../navigation.js";
export type * from "../pageHeader.js";
export * from "../forms.js";
export * from "../meter.js";
export * from "../data.js";
export * from "../fileIcon.js";
export type * from "../feedback.js";
export * from "../slot.js";
export * from "../links.js";
export * from "../hostActs.js";
export * from "../viewAsks.js";
export * from "../viewState.js";
export * from "../automation.js";
export * from "../background.js";
export * from "../editor.js";
export * from "../diff.js";
export * from "../log.js";
export { createLogAppender, type AppendSender, type LogAppender, type LogAppenderOptions } from "./logAppender.js";
export { richText, type RichPart } from "./richText.js";
export { virtualRows, type RowRecords, type VirtualRows, type VirtualRowsOptions } from "./rows.js";
export type { Tone } from "../contract.js";
export * from "./i18n.js";
export * from "./format.js";
export * from "./util.js";
export * from "./redraw.js";
export * from "./tellers.js";
export * from "./treeModel.js";
export * from "./folders.js";
export { askWith, type Caller, type Outcome } from "./ask.js";
export { createPoller, type Poller, type PollerOptions, type PollTimers } from "./poller.js";
export { createHost, FS_CHANGED, WATCH_MAX_PATHS, WATCH_MAX_WATCHES, type Host, type HostLink, type PathWatch } from "./host.js";
export { createBackground, type Background, type BackgroundLink, type BackgroundTask } from "./background.js";
export { KEPT_TYPED_MS, createKeptState, type KeptField, type KeptHost, type KeptMap, type KeptRead, type KeptState, type KeptStatus } from "./kept.js";

export { keptState, viewState } from "./stateApi.js";

/** A text node; keep it to change its text with `setText`. */
export function text(data: string | number): WireText {
  return view().text(data);
}

/** An element: a `ui-*` tag, its props, its children (strings become text), handlers of its events. */
export function el<T extends Tag>(tag: T, props?: NodeProps<T>, children?: readonly Child[], on?: EventHandlers<T>): ElementNode<T> {
  return view().el(tag, props, children, on);
}

/** Inserts `node` as child `index` of `parent` (an element, or `ROOT_ID`). */
export function insert(parent: Parent, index: number, node: WireText | WireElement): MutationRecord {
  return view().insert(parent, index, node);
}

/** Removes child `index` of `parent` and everything under it. */
export function remove(parent: Parent, index: number): MutationRecord {
  return view().remove(parent, index);
}

/** Sets a text node's text. */
export function setText(node: WireText, data: string | number): MutationRecord {
  return view().setText(node, data);
}

/**
 * Sets one prop; `null` removes it. On a text field's `value` or a list's `selected` that answers
 * an event, pass its `seq`; left out, the latest the node has had is used.
 */
export function setProp<T extends Tag, K extends keyof NodeProps<T> & string>(
  node: ElementNode<T>,
  name: K,
  value: NodeProps<T>[K] | null,
  seq?: number,
): MutationRecord {
  return view().setProp(node, name, value, seq);
}

/** Sends records to the shell in one message: one batch per update. */
export function send(...records: MutationRecord[]): void {
  view().send(...records);
}

/**
 * Calls a handler of this plugin's backend; rejects with a `CallError` (its `data`: the
 * handler's own error data, when an object). With `{ onProgress }`, each progress report the
 * handler sends runs it, in order, before the promise settles, and keeps a long call alive
 * (15 s from the last report, 10 minutes at most).
 */
export function call<T = unknown>(handler: string, args?: Record<string, unknown>, options?: CallOptions): Promise<T> {
  return view().call<T>(handler, args, options);
}

/**
 * In a view another plugin hosts (a Dashboard panel): asks the host to save `config` as this
 * view's settings. Resolves once saved, the new settings coming back through `onContext`;
 * rejects with a `CallError` (`no-host`, `timeout`, `refused` with the host's reason, `disposed`).
 */
export function saveConfig(config: Record<string, unknown>): Promise<void> {
  return view().saveConfig(config);
}

/** Runs `fn` when the shell is ready, with the slot's context (shaped as `TabContext`, `CardContext`, `StatusContext`). */
export function onInit(fn: (context: Record<string, unknown>, init: InitMessage) => unknown): void {
  view().onInit(fn);
}

/**
 * Runs `fn(data)` each time this plugin's backend sends the event `name` with `pushEvent`;
 * every running view of the plugin in the workspace gets it. Nothing is replayed: read the
 * current state with `call` in `onInit`, and check `data`. A throw fails the view, as in `onInit`.
 */
export function onViewEvent(name: string, fn: (data: unknown) => unknown): void {
  view().onViewEvent(name, fn);
}

/** @deprecated Renamed {@link onViewEvent}; kept so views built against the old name still compile. */
export const onNotice = onViewEvent;

/** The slot's size class (`compact`, `regular`, `wide`), the theme and the locale as last told; `null` before `init`. */
export function environment(): ViewEnvironment | null {
  return view().environment();
}

/**
 * The workspace the view is drawn in, `{ slug, name }` (`init.workspace`, as when the view
 * started); `null` before `init`, outside a workspace, or from an older shell. A route to a page of
 * it is `/w/<slug>/<tab>/<path>`; `workspaceLink` builds one without the slug.
 */
export function viewWorkspace(): ViewWorkspace | null {
  return view().workspace();
}

/**
 * The route of this view's plugin's settings page in its workspace,
 * `/settings/plugins/plugin/<plugin>?ws=<slug>`, and with `key` `#setting-<key>`, which brings that
 * setting into view and rings it: a `ui-link` `href` or a `navigate` route ("Check the token in
 * Settings"). `null` before `init` or from a shell that does not send the workspace and plugin.
 */
export function settingsRoute(key?: string): string | null {
  return view().settingsRoute(key);
}

/**
 * Runs `fn(environment, changed)` when the shell resends `init` with another size class, theme
 * or locale (the slot was resized, the person switched theme or language). The view is not
 * remounted: change the layout with records. Not run for the first `init`: read
 * `init.size` in `onInit`. A throw fails the view, as in `onInit`.
 */
export function onEnvironmentChange(fn: (environment: ViewEnvironment, changed: readonly EnvironmentChange[]) => unknown): void {
  view().onEnvironmentChange(fn);
}

/** Whether the view is shown, as the shell last said; `true` until it says otherwise. */
export function visible(): boolean {
  return view().visible();
}

/**
 * Runs `fn(visible)` when the view stops or starts being shown (a card or a Dashboard panel
 * scrolled out of sight, the window minimised; told after a second out of sight). The shell still
 * applies what a hidden view sends: pause your own work (polling, timers) if you like, and send
 * what changed when `visible` is true again. A throw fails the view, as in `onInit`.
 */
export function onVisibilityChange(fn: (visible: boolean) => unknown): void {
  view().onVisibilityChange(fn);
}

/**
 * Runs `fn()` when the view's pane or tab comes back in front (the person switched back to it, or
 * the window regained the focus while it shows): read again what may have changed meanwhile. It
 * can fire twice in quick succession, so debounce costly work. A throw fails the view, as in `onInit`.
 */
export function onFocus(fn: () => unknown): void {
  view().onFocus(fn);
}

/**
 * Answers a text field's `input` of `seq` (the handler's second argument) with suggestions,
 * shown by the shell in a popup under the field: at most 20, each `{ value, label?, detail? }`;
 * an empty list closes it. Answer every input: the list shown stays until the next answer. The
 * person's choice is put in the field and comes back as its `pick` event `{ value }`.
 */
export function suggest(node: ElementNode<"ui-text-field">, seq: number, items: readonly SuggestItem[]): void {
  view().suggest(node, seq, items);
}

/**
 * Says `text` to a screen reader without showing it (polite unless `assertive`): the result of
 * an action the screen does not say by itself, "Runs moved to place 2". See {@link View.announce}.
 */
export function announce(text: string, options?: AnnounceOptions): void {
  view().announce(text, options);
}

/**
 * Shows a toast in the window's corner the person chose for toasts (on a phone always at the
 * bottom, full width), with at most one action (`{ label: "Undo", run }`);
 * answers its id, which a later `toast` may pass to replace it.
 */
export function toast(text: string, options?: ToastOptions): string {
  return view().toast(text, options);
}

/**
 * Tells the person something failed (a call that failed, a load that timed out, a save refused):
 * a toast in the danger tone; answers its id. Never draw a failure as text in the view's layout:
 * call this, and show a neutral empty state where the content could not load ("Pull requests not
 * loaded", with a Retry button). Options: `id`, the failure's own, so a repeat replaces its toast
 * rather than adding one; `action`, the toast's one button (`{ label: "Retry", run }`);
 * `lasting: true`, which also raises a bell entry through `notify`, once for an id and its text,
 * for a failure the person must still find later. See {@link View.fail}.
 */
export function fail(text: string, options?: FailOptions): string {
  return view().fail(text, options);
}

/**
 * Tells the person that what they launched runs on (a scan, a run, a fetch, a build): a toast in
 * the neutral tone, "Scan started"; answers its id. With `id`, the toast of its end (a `toast` or
 * a `fail` of that id) replaces it. See {@link View.started}.
 */
export function started(text: string, options?: StartedOptions): string {
  return view().started(text, options);
}

/**
 * Opens `url`, an `https:` address, in the Browser tab when the workspace on screen has the Browser
 * plugin (a view of that plugin: the system's browser), else in the system's browser, from an event handler: honoured only
 * within about a second of the person's press that reached this view, one address per press.
 * Rejects with a `CallError`: `not-https`, `no-gesture`, `open-failed`, `disposed`. See
 * {@link View.openExternal}.
 */
export function openExternal(url: string): Promise<void> {
  return view().openExternal(url);
}

/**
 * Puts `text` on the clipboard, from an event handler: needs `capability:clipboard.write` and the
 * person's press within about a second. Rejects with a `CallError`: `too-large`, `not-granted`,
 * `no-gesture`, `clipboard-failed`, `disposed`. See {@link View.copyText}.
 */
export function copyText(text: string): Promise<void> {
  return view().copyText(text);
}

/**
 * Proposes a new conversation in the view's workspace, from an event handler (the person's press
 * within about a second, one per press): `agent`, its `task` put in the composer unsent, `title?`,
 * `workingFolder?`. The shell opens it with "Proposed by <plugin> — review the task, then Send";
 * nothing is sent by itself. Resolves with `{ conversation }`. Rejects with a `CallError`:
 * `invalid`, `no-gesture`, `no-workspace`, `disposed`, or the core's code and words (-32602 for an
 * agent the workspace lacks, -32001 for a refused folder or the rate). See {@link View.proposeConversation}.
 */
export function proposeConversation(options: ProposeOptions): Promise<ProposeResult> {
  return view().proposeConversation(options);
}

/**
 * Asks to start 1 to 10 conversations at once (`{ agent, task, title? }` each). The shell shows a
 * modal go-ahead card; nothing starts until the person presses Start. Resolves with
 * `{ started: [{ id, title }] }`. Rejects with a `CallError` whose code is `declined` on Cancel
 * (`isDeclined(error)`), or `invalid`, `no-workspace`, `disposed`, -32602, -32001 (after a partial failure its `data.started` lists the conversations that did start). See {@link View.startConversations}.
 */
export function startConversations(conversations: readonly StartConversation[]): Promise<StartResult> {
  return view().startConversations(conversations);
}

/**
 * Raises a notification in the bell, "<Plugin>: <title>", with `body?` and a button
 * `action?: { label, route }` that opens a page of the view's workspace (`papote:<route>`, `/w/…`,
 * `show:…`). No press needed; five a minute at most. See {@link View.notify}.
 */
export function notify(options: NotifyOptions): Promise<void> {
  return view().notify(options);
}

/**
 * Runs `handler({ conversation, outcome })` each time a turn of a conversation of the view's
 * workspace ends; answers what removes it. Only a view with a handler hears turn ends. See
 * {@link View.onTurnEnd}.
 */
export function onTurnEnd(handler: (end: TurnEnd) => unknown): () => void {
  return view().onTurnEnd(handler);
}

/**
 * The documents of this view's workspace and plugin that hold unsaved edits, by `doc` id:
 * `{ doc, path?, loaded }`, `loaded: false` for a buffer kept over a reload or a restart that no
 * editor has opened again yet. Ask it at start to mark unsaved tabs before their editors open.
 * Never the text; never rejects but with `disposed`. See {@link View.unsavedDocuments}.
 */
export function unsavedDocuments(): Promise<UnsavedDocument[]> {
  return view().unsavedDocuments();
}

/**
 * Drops this view's document `doc` and its unsaved edits, loaded or only kept over a restart (its
 * file gone, no editor to send `doc.close` to). The text is lost: only after the person chose not to
 * save it. Refused while an editor shows it (send that node `doc.close`). Never rejects but with
 * `disposed`. See {@link View.forgetUnsavedDocument}.
 */
export function forgetUnsavedDocument(doc: string): Promise<void> {
  return view().forgetUnsavedDocument(doc);
}

/**
 * Approves the automation `key` of this view's plugin on this computer, as the panel showed it
 * (`hash`: its `AutomationState.hash` then), from an event handler: the person's press within about
 * a second, one act per press. The shell sends `automation.approve` itself, with the view's own
 * workspace and plugin. Resolves with `{ state }`. Rejects with a `CallError`: `invalid`,
 * `no-gesture`, `no-workspace`, `changed-since-shown` (read the state again and show it),
 * `disposed`, or the core's code and words. See {@link View.approveAutomation}.
 */
export function approveAutomation(key: string, hash: string): Promise<AutomationApproved> {
  return view().approveAutomation(key, hash);
}

/**
 * Approves the automation as {@link approveAutomation} does, then starts a run unless one is going:
 * resolves with `{ state, started }`. The same press rule and rejections. See {@link View.runAutomation}.
 */
export function runAutomation(key: string, hash: string): Promise<AutomationRun> {
  return view().runAutomation(key, hash);
}

/**
 * Turns the automation `key` off on this computer, from an event handler (the same press rule): its
 * approval goes, the automation stays in the file. See {@link View.revokeAutomation}.
 */
export function revokeAutomation(key: string): Promise<void> {
  return view().revokeAutomation(key);
}

/**
 * Runs `fn(context)` each time the shell sends the slot's context again: a tab's address moved
 * (`TabContext`: `path` and `query`), or, in a pane, the work area moved (`PaneContext`).
 */
export function onContext(fn: (context: Record<string, unknown>) => unknown): void {
  view().onContext(fn);
}

/**
 * Changes the address: in a tab, `{ path, query }` replace its part (`/w/dev/files/<path>?<query>`);
 * `{ route }`, or the route alone as a string, goes to a page of the view's own workspace written
 * `papote:<route>` (`navigate(workspaceLink(["files", "a.rs"], { line: "12" }))`) or to any in-app
 * address (`/…`). `replace: true` for hints and scrolling, so Back skips them. A refused one moves
 * nothing and is answered with a `bad-navigate` error.
 */
export function navigate(to: NavigateOptions | string): void {
  view().navigate(to);
}

/** Sends a command to a `ui-code-editor`, a `ui-diff` or a `ui-log` the view placed; its effects come back as events. */
export function command<T extends CommandTag, N extends keyof WidgetCommands[T] & string>(node: ElementNode<T>, name: N, args?: WidgetCommands[T][N]): void {
  view().command(node, name, args);
}

/**
 * Collects output for a `ui-log` and sends it as `append` commands every `flushMs` (50), so a
 * chatty program never posts one message per line. A view that only relays a backend's output
 * should name the view event in the node's `feed` instead: it then skips the worker.
 */
export function logAppender(node: ElementNode<"ui-log">, options?: LogAppenderOptions): LogAppender {
  return createLogAppender((args) => { view().command(node, "append", args); }, options);
}

/** Runs `fn` each time the window is being hidden (maybe to be torn down): write what waits. See {@link View.onFlush}. */
export function onFlush(fn: () => unknown): void {
  view().onFlush(fn);
}

/** Runs `fn` when the view goes away. */
export function onDispose(fn: () => unknown): void {
  view().onDispose(fn);
}

/** Gives up: the shell stops the view and shows `message` with Reload. For a failure the view survives, {@link fail}. */
export function failView(message: string): void {
  view().failView(message);
}

/**
 * Calls a handler of this plugin's backend and checks the answer's shape with `check` (null: wrong
 * shape). Never rejects: a failed call is `{ ok: false, reason }` with the call's message, a wrong
 * shape `reason: unreadable`.
 */
export function ask<T>(handler: string, args: Record<string, unknown>, check: (v: unknown) => T | null, unreadable: string): Promise<Outcome<T>> {
  return askWith((h, a) => call(h, a), handler, args, check, unreadable);
}

/**
 * A poller that reads on a timer, never twice at once, drops the answer of an overtaken read, and
 * stops while the view is hidden (`visible`, `onVisibilityChange`), reading again when it is shown.
 * Call `start()`; pass `timers` in a test. Call it once the view is running (it registers a
 * visibility handler).
 */
export function poller<T>(options: PollerOptions<T>): Poller {
  const made = createPoller<T>({
    read: () => options.read(),
    onAnswer: (value) => { options.onAnswer(value); },
    onError: (e) => { options.onError?.(e); },
    everyMs: options.everyMs,
    isVisible: () => (options.isVisible ? options.isVisible() : visible()),
    ...(options.timers ? { timers: options.timers } : {}),
    ...(options.readOnStart === undefined ? {} : { readOnStart: options.readOnStart }),
  });
  onVisibilityChange((shown) => { made.setVisible(shown); });
  return made;
}

const host = createHost({ call: (handler, args) => call(handler, args), onEvent: (name, fn) => { onViewEvent(name, fn); } });

/**
 * Watches paths of the plugin's granted folders (`papote:watch`): `onChange` gets the paths that
 * changed, within a second or two. See {@link Host.watch}. Needs a running view (`onInit` or later).
 */
export const watchPaths: Host["watch"] = (id, paths, onChange) => host.watch(id, paths, onChange);

/** Shows a folder in the computer's file manager (`papote:reveal`); needs `permissions.host: ["reveal"]`. See {@link Host.reveal}. */
export const revealFolder: Host["reveal"] = (path) => host.reveal(path);

const background = createBackground({ call: (handler, args) => call(handler, args) });

/**
 * Shows work that takes more than a second or two in the tray at the end of the status bar, under
 * `label` (a few plain words: "Indexing the wiki"), until the task's `end()`; `update` changes its
 * label, detail, estimate or progress. At most 4 at once per view; no permission needed. The shell
 * ends them when the view goes. See {@link Background.begin}. Needs a running view (`onInit` or later).
 */
export const beginBackground: Background["begin"] = (label, options) => background.begin(label, options);

/**
 * Runs `work` with `label` shown in the status bar's tray while it runs, ended when it settles:
 * `await trackBackground("Fetching origin", () => call("fetch"))`. See {@link Background.track}.
 */
export const trackBackground: Background["track"] = (label, work, options) => background.track(label, work, options);

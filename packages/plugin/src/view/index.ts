// `@papote/plugin/view`: a plugin view, run by the shell in a Web Worker. It cannot touch the
// page: it describes a tree of `ui-*` components, the shell draws it and sends back the
// person's actions. Bundle the view into one module (plugin.json's `view` path).
//
//   const count = text("0");
//   onInit(() => send(insert(ROOT_ID, 0, el("ui-stack", { gap: 2 }, [
//     el("ui-button", { tone: "primary" }, ["Count"], { press: () => send(setText(count, ++n)) }),
//     el("ui-text", {}, [count]),
//   ]))));

import type { ComponentProps, Tag } from "../components.js";
import type { CommandTag, WidgetCommands } from "../diff.js";
import { createLogAppender, type LogAppender, type LogAppenderOptions } from "./logAppender.js";
import type { InitMessage, MutationRecord, SuggestItem, WireElement, WireText } from "../protocol.js";
import {
  createView,
  type Child,
  type ElementNode,
  type EnvironmentChange,
  type EventHandlers,
  type AnnounceOptions,
  type NavigateOptions,
  type Parent,
  type ToastOptions,
  type View,
  type ViewEnvironment,
} from "./view.js";

export {
  CallError,
  createView,
  type Child,
  type ElementNode,
  type EnvironmentChange,
  type ViewEnvironment,
  type EventHandlers,
  type AnnounceOptions,
  type NavigateOptions,
  type Parent,
  type Port,
  type ToastOptions,
  type View,
} from "./view.js";
export * from "../protocol.js";
export type * from "../components.js";
export type * from "../list.js";
export type * from "../display.js";
export * from "../slot.js";
export * from "../links.js";
export * from "../editor.js";
export * from "../diff.js";
export * from "../log.js";
export { createLogAppender, type AppendSender, type LogAppender, type LogAppenderOptions } from "./logAppender.js";
export { richText, type RichPart } from "./richText.js";
export { virtualRows, type RowRecords, type VirtualRows, type VirtualRowsOptions } from "./rows.js";
export type { Tone } from "../contract.js";

let current: View | null = null;

/** The worker's view, made on first use: it listens to the shell from then on. */
function view(): View {
  if (!current) {
    const scope = globalThis as { postMessage?: unknown; addEventListener?: unknown };
    if (typeof scope.postMessage !== "function" || typeof scope.addEventListener !== "function") {
      throw new TypeError("@papote/plugin/view runs in a Papote view's Web Worker");
    }
    current = createView(globalThis);
  }
  return current;
}

/** A text node; keep it to change its text with `setText`. */
export function text(data: string | number): WireText {
  return view().text(data);
}

/** An element: a `ui-*` tag, its props, its children (strings become text), handlers of its events. */
export function el<T extends Tag>(tag: T, props?: ComponentProps[T], children?: readonly Child[], on?: EventHandlers<T>): ElementNode<T> {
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
export function setProp<T extends Tag, K extends keyof ComponentProps[T] & string>(
  node: ElementNode<T>,
  name: K,
  value: ComponentProps[T][K] | null,
  seq?: number,
): MutationRecord {
  return view().setProp(node, name, value, seq);
}

/** Sends records to the shell in one message: one batch per update. */
export function send(...records: MutationRecord[]): void {
  view().send(...records);
}

/** Calls a handler of this plugin's backend; rejects with a `CallError`. */
export function call<T = unknown>(handler: string, args?: Record<string, unknown>): Promise<T> {
  return view().call<T>(handler, args);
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
 * Shows a toast at the bottom of the window, with at most one action (`{ label: "Undo", run }`);
 * answers its id, which a later `toast` may pass to replace it.
 */
export function toast(text: string, options?: ToastOptions): string {
  return view().toast(text, options);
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

/** Runs `fn` when the view goes away. */
export function onDispose(fn: () => unknown): void {
  view().onDispose(fn);
}

/** Gives up: the shell stops the view and shows `message`. */
export function fail(message: string): void {
  view().fail(message);
}

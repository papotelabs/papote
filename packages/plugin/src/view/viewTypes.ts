// The types of a view's side of the contract (`View` and what it takes), apart from their
// implementation in view.ts, which re-exports them.

import type { ComponentEvents, ComponentProps, Tag } from "../components.js";
import type { CommandTag, WidgetCommands } from "../diff.js";
import type { Tone } from "../contract.js";
import { ROOT_ID, type InitMessage, type NavigateMessage, type ThemeInfo, type ViewSize, type MutationRecord, type SuggestItem, type WireElement, type WireText, type WorkerMessage } from "../protocol.js";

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
  /** Replaces the toast of that id if it is still shown; a fresh id otherwise. */
  id?: string;
  tone?: Tone;
  /** One button: `label` (**Undo**) and what pressing it runs. */
  action?: { label: string; run: () => unknown };
  /** How long it stays; the shell's default otherwise (6 s, 10 s with an action). */
  timeoutMs?: number;
}

/**
 * What a repeated `init` may change without remounting the view: the slot's size class, the
 * theme and the locale. `api`, `slot` and `context` stay those of the first `init`.
 */
export interface ViewEnvironment {
  readonly size: ViewSize;
  readonly theme: ThemeInfo;
  readonly locale: string;
}

/** Which part of the environment changed. */
export type EnvironmentChange = keyof ViewEnvironment;

/** How {@link View.announce} is read: `assertive` interrupts the reader (an action failed). */
export interface AnnounceOptions {
  assertive?: boolean;
}

/** Where {@link View.navigate} goes: see {@link NavigateMessage}. */
export type NavigateOptions = Omit<NavigateMessage, "t">;

/**
 * A failed `call`: the handler's own error when it threw one. `data` is that error's own `data`
 * when it is an object of at most 4 KiB of JSON (`{ reason: "needs-approval" }`), so a view can
 * act on why; absent when the handler gave none or gave something else.
 */
export class CallError extends Error {
  override name = "CallError";
  constructor(
    readonly code: number | string,
    message: string,
    readonly data?: Readonly<Record<string, unknown>>,
  ) {
    super(message);
  }
}

export interface View {
  /** A text node; keep it to change its text with `setText`. */
  text(data: string | number): WireText;
  /** An element: a `ui-*` tag, its props, its children, and handlers of its events. */
  el<T extends Tag>(tag: T, props?: ComponentProps[T], children?: readonly Child[], on?: EventHandlers<T>): ElementNode<T>;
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
  setProp<T extends Tag, K extends keyof ComponentProps[T] & string>(
    node: ElementNode<T>,
    name: K,
    value: ComponentProps[T][K] | null,
    seq?: number,
  ): MutationRecord;
  /** Sends records to the shell, in order, in one message: send one batch per update. */
  send(...records: MutationRecord[]): void;
  /**
   * Calls a handler of this plugin's backend. Resolves with its value (typed as you assert it),
   * rejects with a {@link CallError}: code `disposed` for a call still waiting when the view
   * goes away, or made after.
   */
  call<T = unknown>(handler: string, args?: Record<string, unknown>): Promise<T>;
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
   * data }` in a card, `{ id }` in a status item. Draw from there.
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
   * Answers the text field's `input` of `seq` with suggestions, shown by the shell in a popup
   * under the field (at most 20; an empty list closes it). An answer for an older `seq` than the
   * field's latest is dropped by the shell. The person's choice comes back as the field's `pick`.
   */
  suggest(node: ElementNode<"ui-text-field">, seq: number, items: readonly SuggestItem[]): void;
  /**
   * Shows a toast at the bottom of the window; answers its id. With `action`, the shell shows
   * one button and `action.run` runs when the person presses it (once; not after the toast is
   * gone). Giving the `id` of a toast still shown replaces it.
   */
  toast(text: string, options?: ToastOptions): string;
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
   * `papote:settings/plugins/<id>`), or `/…`, any in-app address; a string alone is a `route`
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
  /** Runs `fn` when the view goes away; the worker is stopped a second later. */
  onDispose(fn: () => unknown): void;
  /** Gives up: the shell stops the view and shows `message` with Reload. */
  fail(message: string): void;
}


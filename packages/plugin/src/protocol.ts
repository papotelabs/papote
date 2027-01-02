// The messages between a plugin view's Web Worker and the shell (wiki: Remote rendering,
// "Message kinds"). Papote's own contract, versioned with the manifest's `api`: the one
// definition, used by the shell (which checks what a worker sends against it) and by views.

import type { Tone } from "./contract.js";
import type { AutomationMessage } from "./automation.js";
import type { CopyTextMessage, OpenExternalMessage } from "./hostActs.js";
import type { NotifyMessage, ProposeMessage, StartMessage, TurnEndedMessage, WatchTurnsMessage } from "./viewAsks.js";
import type { StateGetMessage, StateSetMessage } from "./viewState.js";
import type { UnsavedDocumentsMessage, UnsavedForgetMessage } from "./editor.js";

/** The view contract this version speaks, sent in `init`. */
export const VIEW_API = 1;

/** The root node's id: a view inserts its first nodes under it. */
export const ROOT_ID = "~";

/** A text node. */
export interface WireText {
  id: string;
  kind: "text";
  data: string;
}

/** An element: a `ui-*` tag, its props, the events it listens to, its children. */
export interface WireElement {
  id: string;
  kind: "element";
  tag: string;
  props: Record<string, unknown>;
  events: string[];
  children: WireNode[];
}

/** A node as a view sends it in an `insert`. Ids are the view's, unique in the view. */
export type WireNode = WireText | WireElement;

/** One change to a view's tree. */
export type MutationRecord =
  /** Inserts `node` and its subtree as child `index` of `parent`. */
  | { op: "insert"; parent: string; index: number; node: WireNode }
  /** Removes child `index` of `parent` and everything under it. */
  | { op: "remove"; parent: string; index: number }
  /** Sets a text node's text. */
  | { op: "text"; id: string; data: string }
  /**
   * Sets one prop; `null` removes it. `seq`: on a text field's `value` or a list's `selected`, the
   * latest `input` or `select` of that node the view had seen; the shell drops it when older than
   * the person's latest.
   */
  | { op: "prop"; id: string; name: string; value: unknown; seq?: number };

/**
 * A transient message in the window's corner the person chose for toasts (bottom left unless they
 * changed it; on a phone always at the bottom, full width), with at most one action (**Undo**). The
 * shell shows three at once at most; it closes one after `timeoutMs` (default 6 s, 10 s with an
 * action or a cause, more for a long text; kept between 2 and 30 s), and while the pointer or focus is on it the time stops. A
 * toast with the `id` of one still shown replaces it, whichever view of the plugin (in the same
 * workspace) showed that one: two views that tell the same failure under one id show one toast,
 * which is then the last view's. An id the toolkit made ({@link freshToastId}) or no id is the
 * view's own: it replaces no other view's toast. An action needs an `id`: pressing it sends
 * `toast-action` with that id to the view that showed the toast last. A toast with an action
 * goes when that view does; one without stays until its time is up. Not saved, not shown again
 * after a reload.
 */
export interface ToastMessage {
  t: "toast";
  /** The toast's id, at most 64 characters: the author's, shared by the plugin's views, or the toolkit's own. */
  id?: string;
  /** A sentence or two, at most 600 characters (longer is cut, with an ellipsis). */
  text: string;
  tone?: Tone;
  /**
   * `label`: at most 40 characters. `open`: an `https:` address the shell opens in the system's
   * browser when the button is pressed (it shows the address's host, and the whole address on
   * hover); any other address drops the action. Without `open`, the action needs the toast's `id`.
   */
  action?: { label: string; open?: string };
  timeoutMs?: number;
  /**
   * For a failure (`tone: "danger"`): what caused it (the error's message, a command's output), at
   * most {@link TOAST_CAUSE_MAX} characters. Only with it does the shell offer **Investigate** on
   * the toast; the toolkit's `fail` always gives one, unless told `cause: null`.
   */
  cause?: string;
}

/** A toast's `cause` is cut to this. */
export const TOAST_CAUSE_MAX = 2000;

/**
 * The id the toolkit gives a toast whose author gave none: `toast-1`, `toast-2`…, counted in
 * each view. Two views of a plugin make the same ones for unrelated toasts, so the shell keeps
 * such an id the view's own ({@link isFreshToastId}).
 */
export const freshToastId = (n: number): string => `toast-${n}`;

/** Whether `id` is one {@link freshToastId} makes, which replaces a toast of its own view only. */
export const isFreshToastId = (id: string): boolean => /^toast-\d+$/.test(id);

/**
 * A view changes the address (wiki: URL format, "A plugin's part of the address"). In a tab,
 * `path` and `query` replace the tab's part of the address (the shell keeps its own parameters,
 * `c` and `pane` among them); either left out stays as it is. `route` goes to another page
 * instead: a page of the view's own workspace as `papote:<route>` (`papote:files/a.rs?line=3`,
 * `papote:settings/plugins/plugin/<id>`: what `workspaceLink` builds), resolved against the
 * workspace the view is drawn in as a `ui-link`'s `href` is, or an in-app address
 * (`/w/dev/files/a.rs?line=3`), checked as a status item's link is; a pane may only use `route`.
 * `replace`: no new history entry (hints, scrolling, typing). More than 10 a second are dropped;
 * one the shell refuses is answered with an `error` of code `bad-navigate`, and nothing moves.
 */
export interface NavigateMessage {
  t: "navigate";
  /** Decoded segments, each non-empty, not `.` or `..`, without control characters. */
  path?: string[];
  /** String values; the shell's own keys (`c`, `pane`, `rpane`, `palette`, `preview`, `ws`, `q`, `plugin`, `show`, `wt`, `end`) are dropped. */
  query?: Record<string, string>;
  /** `papote:<route>` (the view's own workspace) or `/…` (any in-app address); not with `path` or `query`. */
  route?: string;
  /**
   * The worktree to show, the shell's key `wt`: a slug of `.papote/work/` (lowercase letters,
   * digits and `-`, neither first nor last, at most 64 characters), or `null` for the main
   * checkout. Alone, it changes only `wt` on the address as it stands, so any view that may
   * navigate can send it (a tab, a pane, a status item); with `path`, `query` or `route`, it sets
   * `wt` on the address they lead to. Every view of the workspace is then told it as its
   * environment's `worktree`.
   */
  worktree?: string | null;
  replace?: boolean;
}

/**
 * A command to a rich widget the view placed (`ui-code-editor`: wiki, Code editor widget,
 * "Commands: view to widget"). Fire and forget: its effects come back as events. An unknown
 * name, or a node that takes no commands, is refused with `bad-command`.
 */
export interface CommandMessage {
  t: "command";
  node: string;
  name: string;
  args: Record<string, unknown>;
}

/**
 * A view hosted in another plugin's view slot (a Dashboard panel) asks its host to save its own
 * settings (wiki: Dashboard plugin, decision 6): `config` replaces them whole. The shell relays it
 * to the hosting view as the `ui-slot`'s `config` event and answers with a `result` of the same
 * `id` (one count with `call`'s): `ok` when the host saved them (the new ones then come in
 * `context`), else an error: `no-host` (not hosted, or the host keeps no settings), `timeout`
 * (no answer in 15 s), `refused` (the host's message: too large, the save failed).
 */
export interface ConfigMessage {
  t: "config";
  id: number;
  config: Record<string, unknown>;
}

/**
 * Something said to a screen reader, not shown: the result of an action the view took for the
 * person ("Runs moved to place 2"). The shell reads it out in the view's own live region, polite
 * unless `assertive` (kept for what cannot wait: an action failed). One line, cut to
 * {@link ANNOUNCE_TEXT_MAX} characters; blank is nothing. At most one each
 * {@link ANNOUNCE_GAP_MS}: one sent sooner waits, and a newer one replaces it (the latest wins).
 */
export interface AnnounceMessage {
  t: "announce";
  text: string;
  assertive?: boolean;
}

/** An announcement is cut to this many characters. */
export const ANNOUNCE_TEXT_MAX = 300;
/** Two announcements of a view are read at least this far apart. */
export const ANNOUNCE_GAP_MS = 500;

/** One suggestion for a text field: `value` is what choosing it puts in the field; `label` is shown (`value` if left out), `detail` beside it, muted. */
export interface SuggestItem {
  value: string;
  label?: string;
  detail?: string;
}

/**
 * Suggestions for what the person is typing in a `ui-text-field` (wiki: Remote rendering, "Text
 * fields: the shell owns the value"): the answer to its `input` of `seq`. The shell shows them in
 * its own popup under the field and handles the arrows, Enter and Escape itself; it drops an
 * answer whose `seq` is not the field's latest input, keeps the first {@link SUGGEST_MAX} items and
 * cuts each text to {@link SUGGEST_TEXT_MAX} characters. Empty `items` closes the popup. The list
 * shown stays until the next answer: a view that suggests answers every input. Choosing an item
 * sets the field's value to its `value` and sends the field's `pick` event `{ value }` with a new
 * `seq` (as an `input` when the view does not listen to `pick`).
 */
export interface SuggestMessage {
  t: "suggest";
  node: string;
  seq: number;
  items: SuggestItem[];
}

/** The shell shows at most this many suggestions of one answer. */
export const SUGGEST_MAX = 20;
/** A suggestion's value, label and detail are cut to this many characters. */
export const SUGGEST_TEXT_MAX = 200;

/**
 * One progress report of a long handler call (`call(handler, args, { onProgress })`): how far it
 * is (`progress`, a finite number ≥ 0), what that reaches when done (`total`, when the plugin
 * knows) and what it is doing (`message`, one line of at most 200 characters).
 */
export interface CallProgress {
  progress: number;
  total?: number;
  message?: string;
}

/** What a view's worker may send. */
export type WorkerMessage =
  | { t: "mutations"; records: MutationRecord[] }
  /** `progress: true`: the view hears the handler's progress reports (`call-progress`) before the `result`. */
  | { t: "call"; id: number; handler: string; args: Record<string, unknown>; progress?: true }
  | { t: "pong" }
  /** The view gave up: the shell stops it and shows `message`. */
  | { t: "error"; code: string; message: string }
  | ToastMessage
  | NavigateMessage
  | CommandMessage
  | ConfigMessage
  | AnnounceMessage
  | SuggestMessage
  | OpenExternalMessage
  | CopyTextMessage
  | ProposeMessage
  | NotifyMessage
  | StartMessage
  | WatchTurnsMessage
  | StateGetMessage
  | StateSetMessage
  | AutomationMessage
  | UnsavedDocumentsMessage
  | UnsavedForgetMessage;

export interface ThemeInfo {
  mode: "light" | "dark";
  tokens: Record<string, string>;
}

/** How much room the slot gives. */
export type ViewSize = "compact" | "regular" | "wide";

/**
 * The first message: the view may draw. Sent again, whole, when the slot's size class, the theme
 * or the locale changes; a repeat changes only `size`, `theme` and `locale` (the view toolkit's
 * `onEnvironmentChange`), never remounts the view.
 */
export interface InitMessage {
  t: "init";
  /** {@link VIEW_API}. */
  api: number;
  /** `shell.tab`, `shell.status` or `conversation.card`. */
  slot: string;
  /** What the slot passes: see {@link TabContext}, {@link CardContext}, {@link StatusContext}. */
  context: Record<string, unknown>;
  theme: ThemeInfo;
  locale: string;
  size: ViewSize;
  /**
   * The workspace the view is drawn in, as it was when the view started (a rename later is not
   * told). In every slot: a tab, a pane, a status item, a card, a viewer, a lent view (a Dashboard
   * panel). Absent when the view stands in no workspace, and from a shell older than this field.
   */
  workspace?: ViewWorkspace;
  /** The view's own plugin id; absent from a shell older than this field. */
  plugin?: string;
  /**
   * The worktree the address shows (the shell's key `wt`, a slug of `.papote/work/`), `null` for
   * the main checkout, told again when it changes as the size, theme and locale are. Only a view
   * of the workspace on screen is told one. Absent from a shell older than this field: `null`.
   */
  worktree?: string | null;
}

/** The workspace a view is drawn in (`init.workspace`): its slug, as in `/w/<slug>`, and its name. */
export interface ViewWorkspace {
  slug: string;
  name: string;
}

/**
 * The plugin's backend told its views something (`view.event` `{ name, data }`, relayed by the
 * core as `plugin.event`). Sent any time after `init` to every running view of that plugin in
 * the workspace, whatever its slot, and to no other plugin's. An event, not state: nothing is
 * stored or replayed, so a view that starts later asks with `call`.
 */
export interface ViewEventMessage {
  /** `"view-event"`; `"notice"` is its old tag, still accepted when received (an older shell sends it). */
  t: "view-event" | "notice";
  /** What happened: a bare identifier (letters, digits, `_`, `.`; starting with a letter). */
  name: string;
  /** Any JSON, at most 64 KiB; `null` when the backend sent none. */
  data: unknown;
}

/**
 * Why the shell refused a record, a command or a `navigate` (`bad-navigate`, `node` null), sent back
 * in an `error`; `bad-frame`: a `ui-frame` whose `src` is not a granted `http(s)` origin, drawn as a
 * refusal line instead.
 */
export type RefusalCode = "bad-tag" | "bad-prop" | "bad-node" | "bad-record" | "bad-command" | "bad-navigate" | "bad-frame";

/** What the shell sends a view. */
export type ShellMessage =
  | InitMessage
  /** The person acted on `node`, which listed `name` in its events. `seq`: on `input` and `select`. */
  | { t: "event"; node: string; name: string; payload: unknown; seq?: number }
  /**
   * The answer to a `call`; `error` is the handler's own when it threw one, with its `data` when
   * that was an object of at most 4 KiB of JSON.
   */
  | { t: "result"; id: number; ok: true; value: unknown }
  | { t: "result"; id: number; ok: false; error: { code: number | string; message: string; data?: Record<string, unknown> } }
  /** A progress report of the handler of `call` `id`, sent with `progress: true`; always before its `result`. */
  | ({ t: "call-progress"; id: number } & CallProgress)
  /** A record was refused (the others of its batch were applied), or a command or a `navigate` was. */
  | { t: "error"; code: RefusalCode; node: string | null; message: string }
  /** The watchdog: answer `pong`, or the shell stops the view after 10 s. */
  | { t: "ping" }
  | ViewEventMessage
  /**
   * The slot's context changed (a tab's address moved: a link, Back, Forward, the view's own
   * `navigate`; or the person clicked a web link into the tab, `TabContext.clickedLink`, at the
   * address already shown): the whole new context, as `init` would carry it. Never before `init`.
   */
  | { t: "context"; context: Record<string, unknown> }
  /**
   * The view stopped being shown (its card or panel scrolled out of sight, the window minimised),
   * told after it stays so for a second; `visible` when it shows again. The shell still applies
   * what the view sends while hidden, and pings it less often (every 30 s); the view may hold back
   * its own work (polling, timers) and, on `visible`, send what changed. Never before `init`; a view
   * hidden from the start gets `hidden` right after it.
   */
  | { t: "hidden" }
  | { t: "visible" }
  /**
   * The view's pane or tab came back in front (the person switched back to it, or the window
   * regained the focus while it shows): a moment to read again what may have changed on disk or
   * elsewhere. Sent only to a running view that is shown; never before `init`. It may come with
   * `visible`, or alone; a view should debounce its work.
   */
  | { t: "focus" }
  /** The person pressed the action of the view's toast `id`; the toast is gone. */
  | { t: "toast-action"; id: string }
  /** A turn of the view's workspace ended; only while the view watches (`watch-turns`). */
  | TurnEndedMessage
  /**
   * The window is being hidden, and may be torn down without another word (a reload, a quit):
   * write now what waits to be written (typed text in its debounce). The view keeps running. May
   * come more than once; never before `init`. An older view ignores it.
   */
  | { t: "flush" }
  /** The view goes away; its worker is stopped a second later. */
  | { t: "dispose" };

/** `context` in a `shell.tab` view; sent again as `context` when the address changes. */
export interface TabContext {
  /** The tab's bare id. */
  tab: string;
  /** The address after the tab, decoded: `/w/dev/files/src/main.rs` gives `["src", "main.rs"]`. */
  path: string[];
  /** The address's parameters but the shell's own: `?line=15` gives `{ line: "15" }`. */
  query: Record<string, string>;
  /**
   * The address the person just clicked, as `query.open` holds it: a web link (a message's, a
   * document's, a log's, a pill's...) the shell routed to this tab, the Browser plugin's
   * (`shell.link` scheme `browser`). Set by the shell alone, in the one `init` or `context` of the
   * navigation its click made (sent even when the address was already shown), and never again for
   * it: absent when the address came any other way (typed, a query, a message's route link, a
   * view's `navigate`, a reload, Back or Forward), so such an address is not loaded unasked.
   */
  clickedLink?: string;
}

/** Where the work area stands: the shown tab and its part of the address. */
export interface RouteInfo {
  /** The shown tab's id as the address names it; null when none is shown. */
  tab: string | null;
  path: string[];
  query: Record<string, string>;
}

/** `context` in a `shell.pane` view; sent again as `context` when the address changes. */
export interface PaneContext {
  /** The pane's bare id. */
  pane: string;
  /** The tab whose left column holds it; null for a pane of the right bar. */
  tab: string | null;
  /** Read only: where the work area stands. A pane goes elsewhere with `navigate { route }`. */
  route: RouteInfo;
}

/** `context` in a `shell.viewer` view: what to show, placed by another plugin's `ui-slot`. */
export interface ViewerContext {
  name: string;
  path?: string;
  mime: string;
  size?: number;
  source: "file" | "attachment" | "data";
}

/**
 * `context` in a `shell.widget` view: the props the widget declares in its manifest entry, as the
 * placing view's `ui-slot` gave them and the shell checked them (an undeclared key or a value of
 * the wrong type is already dropped, so every key present is declared; one may still be absent).
 */
export type WidgetContext = Record<string, unknown>;

/** `context` in a `conversation.card` view. */
export interface CardContext<Data = unknown> {
  /** The card's id in the conversation. */
  id: string;
  /** The card kind, as the tool result named it. */
  kind: string;
  /**
   * What the tool result put in `_meta["papote/card"].data`, saved with the conversation.
   * A card from an older version of the plugin may have another shape: check it.
   */
  data: Data;
}

/** `context` in a `shell.status` view. */
export interface StatusContext {
  /** The status item's bare id. */
  id: string;
}

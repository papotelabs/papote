// A page-runtime view's contract: the module a power plugin's `"runtime": "page"` entry names runs in
// Papote's own window, not in a worker, and draws with the DOM itself (wiki: Plugin sandbox › The page runtime).
// Only a plugin whose grant records `power` gets one; in safe mode none runs. The module exports
// `mount(root, ctx)`; these types are what it receives.

import type { NavigateMessage, ThemeInfo, ToastMessage, ViewSize } from "./protocol.js";
import type { ProposeOptions, ProposeResult } from "./viewAsks.js";
import type { ViewStateStore } from "./viewState.js";

// What `ctx.proposeConversation` takes, answers and rejects with: the worker view's own, one copy.
export { CallError } from "./callError.js";
export { ACT_GESTURE_MS } from "./hostActs.js";
export { ASK_TITLE_MAX, PROPOSE_TASK_MAX, type ProposeOptions, type ProposeResult, type ViewAskErrorCode } from "./viewAsks.js";

/** Stops a host API subscription (`onChange`); calling it again does nothing. */
export type PapoteUnsubscribe = () => void;

// The host's functions use no `this`: page code may take them apart (`const { go } = papote.navigation`).

/** `papote.navigation`: the address of Papote's window. */
export interface PapoteNavigation {
  /** The address as it stands, path and query (`/w/dev/board?c=…`). */
  current: () => string;
  /** Called with the new address each time it moves. */
  onChange: (fn: (address: string) => void) => PapoteUnsubscribe;
  /** Only with `"write"`: goes to an address of Papote's (it starts with `/`); throws for anything else. */
  go?: (to: string, options?: { replace?: boolean }) => void;
}

/** A workspace as `papote.workspaces` lists it. */
export interface PapoteWorkspace {
  slug: string;
  name: string;
}

/** `papote.workspaces`: the person's workspaces and the one open. */
export interface PapoteWorkspaces {
  list: () => PapoteWorkspace[];
  /** The workspace the window shows (a tab of it, or a Settings page about it); null elsewhere. */
  current: () => string | null;
  /** Called when the list or the open workspace changes. */
  onChange: (fn: (current: string | null) => void) => PapoteUnsubscribe;
  /** Only with `"write"`: opens a workspace of the list; throws for an unknown slug. */
  open?: (slug: string) => void;
}

/** A header tab as `papote.tabs` lists it. */
export interface PapoteTab {
  /** Its part of the address (`/w/<ws>/<id>`). */
  id: string;
  title: string;
  /** The plugin lending it. */
  plugin?: string;
}

/** `papote.tabs`: the header tabs of the open workspace. */
export interface PapoteTabs {
  list: () => PapoteTab[];
  /** The tab shown, or null (no workspace, or a page that is no tab). */
  current: () => string | null;
  /** Called when the list or the tab shown changes. */
  onChange: (fn: (current: string | null) => void) => PapoteUnsubscribe;
  /** Only with `"write"`: shows a tab of the list; throws for an unknown id. */
  open?: (id: string) => void;
}

/** A conversation as `papote.conversations` lists it. */
export interface PapoteConversation {
  id: string;
  title: string;
  /** When it last changed, in ms since the epoch. */
  updated: number;
}

/** `papote.conversations`: the conversations of the open workspace. */
export interface PapoteConversations {
  /** Most recently changed first. */
  list: () => PapoteConversation[];
  /** The conversation open in the panel, or null. */
  current: () => string | null;
  /** Called when the list or the open conversation changes. */
  onChange: (fn: (current: string | null) => void) => PapoteUnsubscribe;
  /** Only with `"write"`: opens a conversation of the list; throws for an unknown id. */
  open?: (id: string) => void;
  /** Only with `"write"`: opens the New conversation form with `prompt` in its message box. It never sends. */
  start?: (options?: { prompt?: string }) => void;
}

/** What `papote.theme.onChange` is told. */
export interface PapoteThemeChange {
  mode: "light" | "dark";
  tokens: Record<string, string>;
}

/** `papote.theme`: light or dark, and the page's colours. */
export interface PapoteTheme {
  mode: () => "light" | "dark";
  /** The tokens a view's `ctx.theme.tokens` has (`surface`, `text`, `accent`…), as drawn now. */
  tokens: () => Record<string, string>;
  onChange: (fn: (theme: PapoteThemeChange) => void) => PapoteUnsubscribe;
  /**
   * Only with `"write"`: sets CSS custom properties on the page's root (`{ "--accent": "#c33" }`;
   * a name without `--` gets it), replacing what this plugin set before; `null` removes them all.
   * They are removed when the plugin's interface changes end.
   */
  setTokens?: (tokens: Record<string, string> | null) => void;
}

/** A command as `papote.commands.list` lists it. */
export interface PapoteCommandInfo {
  /** `<owner>.<id>`: `papote.…` for Papote's own. */
  id: string;
  title: string;
  /** Who it is from, as the person reads it. */
  owner: string;
  /** Its keys now: the person's own, else its defaults. */
  keys: string[];
}

/** What `papote.commands.add` takes. */
export interface PapoteCommand {
  /** Bare id, letters, digits, `_`, `-` and `.`; adding an id again replaces it. */
  id: string;
  /** Its name in the Ctrl K palette. */
  title: string;
  /** Its default keys (`Mod+Shift+B`); a key Papote keeps (Ctrl K, Ctrl ,, Esc) is refused. */
  keys?: string[];
  /** Runs when it is picked or its key pressed. */
  run: () => void | Promise<void>;
}

/** `papote.commands`: the palette's commands and the keymap. */
export interface PapoteCommands {
  list: () => PapoteCommandInfo[];
  /** Only with `"write"`: adds a palette entry and its shortcut; throws for a bad id or key, or a key Papote keeps. */
  add?: (command: PapoteCommand) => void;
  /** Only with `"write"`: removes a command this plugin added. */
  remove?: (id: string) => void;
}

/**
 * Papote's own interface as a power plugin may read and change it, for the hooks its manifest's
 * `ui.hooks` declares: a namespace is present only when declared, and its writers (`go`, `open`,
 * `start`, `setTokens`, `add`, `remove`) only with `"write"`. Every subscription and everything
 * added ends when the plugin's interface changes end (it is switched off, removed, or Papote runs
 * in safe mode); a callback that throws is caught and logged with the plugin's name.
 */
export interface PapoteHost {
  readonly navigation?: PapoteNavigation;
  readonly workspaces?: PapoteWorkspaces;
  readonly tabs?: PapoteTabs;
  readonly conversations?: PapoteConversations;
  readonly theme?: PapoteTheme;
  readonly commands?: PapoteCommands;
}

/** What a power plugin's `ui.module` exports. */
export interface UiModule {
  /** Runs when the plugin's interface changes start; what it answers runs when they end. A throw or rejection is reported, never breaking Papote. */
  // eslint-disable-next-line @typescript-eslint/no-invalid-void-type -- a `start` with no `return` is typed `void`, and fits.
  start(papote: PapoteHost): void | (() => void) | Promise<void | (() => void)>;
}

/** What a page view is told again when it changes: the slot's size class, the theme, the locale, the worktree shown. */
export interface PageEnvironment {
  size: ViewSize;
  theme: ThemeInfo;
  locale: string;
  /** The worktree the address shows (`wt`, a slug of `.papote/work/`); `null`: the main checkout. */
  worktree: string | null;
}

/** Something the plugin's backend told its views (`plugin.event`), as a worker view's `view-event`. */
export interface PageViewEvent {
  name: string;
  data: unknown;
}

/** What each `ctx.on` name hands its callback. */
export interface PageEventPayloads {
  /** The slot's context changed (a tab's address moved): the new one. */
  context: Record<string, unknown>;
  /** The size class, theme, locale or worktree changed: all four as they are now. */
  environment: PageEnvironment;
  /** The view's slot came back on screen. */
  visible: undefined;
  /** The view's slot went out of sight (a hidden tab, a folded panel). */
  hidden: undefined;
  /** The plugin's backend told its views something. */
  event: PageViewEvent;
}

/** The names `ctx.on` takes. */
export type PageEvent = keyof PageEventPayloads;

/** A page view's toast: as a worker view's, with what its action runs. */
export interface PageToast extends Omit<ToastMessage, "t"> {
  /** Runs when the person presses the toast's action (an `action` and an `id` are needed). */
  onAction?: () => void;
}

/** Where a page view moves the address: as a worker view's `navigate`, or a route alone. */
export type PageNavigate = Omit<NavigateMessage, "t"> | string;

/** An embedded page, as `ui-frame` takes it; its origin must be granted by `permissions.embed`. */
export interface PageFrameOptions {
  /** An `http:` or `https:` address of a granted origin. */
  src: string;
  /** What the frame shows, for a screen reader. */
  title: string;
  /** Its height in rem, 4 to 80; by default it fills its box. */
  height?: number;
  /** Permission policy features (`fullscreen`, `clipboard-write`), kept to those the manifest's `frames` allows for the origin. */
  allow?: string[];
  /** A power plugin's frame is not sandboxed unless this is true. */
  sandbox?: boolean;
}

/** What `mount` receives besides its root. */
export interface PageContext {
  /** The view protocol's version (`VIEW_API`). */
  readonly api: number;
  /** The slot drawn: `shell.tab`, `shell.status`, `conversation.card`, `shell.pane`, `shell.viewer`, `shell.widget` or a plugin's view slot. */
  readonly slot: string;
  /** The slot's context as it is now (`on("context")` tells of a change). */
  readonly context: Record<string, unknown>;
  /** The theme as it is now (`on("environment")` tells of a change). */
  readonly theme: ThemeInfo;
  readonly locale: string;
  readonly size: ViewSize;
  /** The worktree the address shows (`wt`), `null` for the main checkout (`on("environment")` tells of a change). */
  readonly worktree: string | null;
  /** The workspace the view is drawn in: its slug, as in `/w/<slug>`. */
  readonly workspace: string;
  /** That workspace's name, as when the view started; absent from an older shell. */
  readonly workspaceName?: string;
  /** The view's own plugin id. */
  readonly plugin: string;
  /** Calls a handler of the plugin's backend (`plugin.call`); rejects with its error. */
  call(handler: string, args?: Record<string, unknown>): Promise<unknown>;
  /**
   * Proposes a new conversation of the view's workspace to `agent`, `task` put in its composer
   * unsent and marked "Proposed by <plugin>"; the shell opens it. Only within {@link ACT_GESTURE_MS}
   * of the person's own press inside this view (its host element or shadow root), one proposal per
   * press: call it straight from the event handler, not after awaiting `call`. Checked as a worker
   * view's `proposeConversation` is. Rejects with a {@link CallError}: `invalid`, `no-gesture`,
   * `no-workspace`, `disposed`, or the core's `-32602` / `-32001`.
   */
  proposeConversation(options: ProposeOptions): Promise<ProposeResult>;
  /**
   * The view's own small store, as a worker view's `viewState` (the same keys, sizes and limits;
   * kept per plugin and workspace across restarts): a sort, a collapsed group, a last filter.
   * Rejects with a {@link CallError}: `invalid`, `no-workspace`, `disposed`, or the core's code.
   * Absent from an older shell.
   */
  readonly state?: ViewStateStore;
  /** Shows a toast signed with the plugin's name. */
  toast(toast: PageToast): void;
  /** Moves the address, checked as a worker view's `navigate` is; a refused one moves nothing. */
  navigate(to: PageNavigate): void;
  /** Listens to `name`; answers what stops listening. A callback that throws fails the view. */
  on<E extends PageEvent>(name: E, fn: (payload: PageEventPayloads[E]) => void): () => void;
  /** Aborted when the view goes. */
  readonly signal: AbortSignal;
  /** A checked `ui-frame`: an iframe of a granted origin, or a refusal line in its place. */
  frame(options: PageFrameOptions): HTMLElement;
  /** Papote's interface, for the hooks the plugin's `ui.hooks` declares. */
  readonly papote?: PapoteHost;
  /** Only for a `wrap` replacement: an element holding the shell's own view, in the host's light DOM (place it with a `<slot>`). */
  readonly original?: HTMLElement;
  /**
   * Only for a component replacement (`ui.replace` of a `ui-<tag>`, whose `context` is `{ tag,
   * props }`): sends the node's event `name` to the worker view that drew it, as the shell's own
   * drawing would (`press`, `change`…); an event the view does not listen to is dropped.
   */
  emit?(name: string, payload?: unknown): void;
}

/** What `mount` may answer: run when the view goes. */
export type PageCleanup = () => void;

/** A page view's module: what its file exports. */
export interface PageModule {
  /**
   * Draws the view into `root`: a shadow root of the view's host element, or the host itself for
   * an entry with `"shadow": false`. A throw or a rejection fails the view.
   */
  // eslint-disable-next-line @typescript-eslint/no-invalid-void-type -- a `mount` with no `return` is typed `void`, and fits.
  mount(root: ShadowRoot | HTMLElement, ctx: PageContext): void | PageCleanup | Promise<void | PageCleanup>;
}

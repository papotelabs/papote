// What a view runtime is started with and what it reports (runtime.ts, pageRuntime.ts), apart
// from the runtime itself; runtime.ts re-exports them.

import type { CallProgress, NavigateMessage, ThemeInfo, ToastMessage, ViewSize, ViewWorkspace } from "./protocol";
import type { ViewActDeps } from "./viewActs";
import type { ViewAskDeps } from "./viewAsks";
import type { ViewAutomationDeps } from "./viewAutomation";
import type { ViewStateDeps } from "./viewState";

/** What a repeated `init` may change: the slot's size class, the theme, the locale, the worktree shown. */
export interface ViewEnvironment {
  size: ViewSize;
  theme: ThemeInfo;
  locale: string;
  /** The worktree the address shows (`?wt`), null for the main checkout (state/router.ts `viewWorktree`). */
  worktree: string | null;
}

export interface ViewSetup {
  /** The slot drawn: `shell.tab`, `shell.status`, `conversation.card`. */
  slot: string;
  /** What the slot's owner passes (a card's `data`…). */
  context: Record<string, unknown>;
  theme?: ThemeInfo;
  locale?: string;
  size?: ViewSize;
  /** The worktree shown; none: the main checkout. */
  worktree?: string | null;
  /** The workspace the view is drawn in, told in every `init`; none: left out. */
  workspace?: ViewWorkspace;
  /** The view's own plugin id, told in every `init`. */
  plugin?: string;
}

export type ViewState =
  | { kind: "loading" }
  /** Running; `drawn` once the first mutations came. */
  | { kind: "running"; drawn: boolean }
  | { kind: "failed"; reason: string };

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

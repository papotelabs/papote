// What a view runtime is started with and what it reports (runtime.ts, pageRuntime.ts), apart
// from the runtime itself; runtime.ts re-exports them.

import type { ThemeInfo, ViewSize, ViewWorkspace } from "./protocol";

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

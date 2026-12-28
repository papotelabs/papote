// What runtime.ts shares with the rest of the shell and keeps apart from the runtime itself: a
// plain copy of a store value, a hosted view's settings refusal, the theme compare. runtime.ts
// re-exports them.

import type { ThemeInfo } from "./protocol";
import type { ViewEnvironment } from "./runtimeTypes";

/**
 * A plain copy of data that may be a reactive store proxy: `postMessage` cannot clone a proxy,
 * and the context is compared by its JSON already.
 */
export function plainCopy<T>(value: T): T {
  const json: unknown = JSON.stringify(value);
  return typeof json === "string" ? (JSON.parse(json) as T) : value;
}

/** What a view not hosted by another plugin's view is told when it writes its settings back. */
export const NOT_HOSTED = "This view is not hosted by a view that keeps its settings.";

/** Why a hosted view's settings were not saved: `no-host`, `timeout` or `refused` (the host's reason). */
export class ConfigRefusal extends Error {
  override name = "ConfigRefusal";
  constructor(
    readonly code: "no-host" | "timeout" | "refused",
    message: string,
  ) {
    super(message);
  }
}

/** What a view is first told of its surroundings: its setup's values, else the defaults. */
export function initialEnvironment(setup: Partial<ViewEnvironment>): ViewEnvironment {
  return {
    size: setup.size ?? "regular",
    theme: setup.theme ?? { mode: "light", tokens: {} },
    locale: setup.locale ?? "en",
    worktree: setup.worktree ?? null,
  };
}

/** The environment with `next` applied, or null when nothing changed. */
export function changedEnvironment(env: ViewEnvironment, next: Partial<ViewEnvironment>): ViewEnvironment | null {
  const size = next.size ?? env.size;
  const theme = next.theme && !sameTheme(next.theme, env.theme) ? next.theme : env.theme;
  const locale = next.locale ?? env.locale;
  const worktree = next.worktree === undefined ? env.worktree : next.worktree;
  if (size === env.size && theme === env.theme && locale === env.locale && worktree === env.worktree) return null;
  return { size, theme, locale, worktree };
}

/** Same mode and the same tokens, whatever their order. */
export function sameTheme(a: ThemeInfo, b: ThemeInfo): boolean {
  if (a.mode !== b.mode) return false;
  const keys = Object.keys(a.tokens);
  return keys.length === Object.keys(b.tokens).length && keys.every((k) => b.tokens[k] === a.tokens[k]);
}

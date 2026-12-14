// What a view is told of its surroundings in `init` and its repeats (protocol.ts, `InitMessage`):
// the slot's size class, the theme, the locale and the worktree shown. A repeated `init` keeps
// only the fields of the right shape that changed. Pure.

import type { InitMessage, ThemeInfo, ViewSize } from "../protocol.js";
import type { EnvironmentChange, ViewEnvironment } from "./viewTypes.js";

const SIZES: readonly unknown[] = ["compact", "regular", "wide"] satisfies ViewSize[];
const isSize = (value: unknown): value is ViewSize => SIZES.includes(value);

function isTheme(value: unknown): value is ThemeInfo {
  if (typeof value !== "object" || value === null) return false;
  const theme = value as { mode?: unknown; tokens?: unknown };
  return (theme.mode === "light" || theme.mode === "dark") && typeof theme.tokens === "object" && theme.tokens !== null;
}

function sameTheme(a: ThemeInfo, b: ThemeInfo): boolean {
  if (a.mode !== b.mode) return false;
  const keys = Object.keys(a.tokens);
  return keys.length === Object.keys(b.tokens).length && keys.every((k) => a.tokens[k] === b.tokens[k]);
}

/** A worktree as the shell tells it (a string, or `null` for the main checkout); undefined for anything else. */
const worktreeOf = (value: unknown): string | null | undefined => (typeof value === "string" || value === null ? value : undefined);

/** The environment `init` tells; a shell older than `worktree` tells the main checkout. */
export const environmentOf = (init: InitMessage): ViewEnvironment => ({ size: init.size, theme: init.theme, locale: init.locale, worktree: worktreeOf(init.worktree) ?? null });

/** A repeated `init` read against `current`: `current` with what changed, and which fields did. */
export function environmentUpdate(
  current: InitMessage,
  next: { size?: unknown; theme?: unknown; locale?: unknown; worktree?: unknown },
): { updated: InitMessage; changed: EnvironmentChange[] } {
  const updated: InitMessage = { ...current };
  const changed: EnvironmentChange[] = [];
  if (isSize(next.size) && next.size !== current.size) {
    updated.size = next.size;
    changed.push("size");
  }
  if (isTheme(next.theme) && !sameTheme(next.theme, current.theme)) {
    updated.theme = next.theme;
    changed.push("theme");
  }
  if (typeof next.locale === "string" && next.locale !== current.locale) {
    updated.locale = next.locale;
    changed.push("locale");
  }
  const worktree = worktreeOf(next.worktree);
  if (worktree !== undefined && worktree !== (current.worktree ?? null)) {
    updated.worktree = worktree;
    changed.push("worktree");
  }
  return { updated, changed };
}

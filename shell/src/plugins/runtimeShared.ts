// What runtime.ts shares with the rest of the shell and keeps apart from the runtime itself: a
// plain copy of a store value, a hosted view's settings refusal, the theme compare. runtime.ts
// re-exports them.

import type { ThemeInfo } from "./protocol";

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

/** Same mode and the same tokens, whatever their order. */
export function sameTheme(a: ThemeInfo, b: ThemeInfo): boolean {
  if (a.mode !== b.mode) return false;
  const keys = Object.keys(a.tokens);
  return keys.length === Object.keys(b.tokens).length && keys.every((k) => b.tokens[k] === a.tokens[k]);
}

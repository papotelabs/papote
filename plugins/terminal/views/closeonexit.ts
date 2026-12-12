// The `closeOnExit` setting (wiki: Terminal plugin, What happens to a session; step 18 part 3b):
// whether a tab whose shell exited closes by itself. Pure: no view, no calls.

import type { Session } from "./model.ts";

export type CloseOnExit = "never" | "clean" | "always";

/** The setting's value in a `look` answer or event; `never` (the default) when it is missing or unknown. */
export function closeOnExitOf(value: unknown): CloseOnExit {
  const v = typeof value === "object" && value !== null && "closeOnExit" in value ? value.closeOnExit : undefined;
  return v === "clean" || v === "always" ? v : "never";
}

/**
 * The sessions of the listing to close for `rule`: the person's own (not an agent's, not a restored
 * tab, which ended with a server restart), ended, and with the code the rule wants. An ended
 * session found at any listing counts, so a tab that was not open when it ended closes at the next.
 */
export function closingOnExit(listing: readonly Session[], rule: CloseOnExit): string[] {
  if (rule === "never") return [];
  return listing
    .filter((s) => s.state === "ended" && !s.agent && !s.restored && (rule === "always" || s.exitCode === 0))
    .map((s) => s.id);
}

// What the tab and the panel draw, worked out from the checked status without drawing: the
// provider's and the key's look, the default model, each tier's line. Plain functions, tested by
// each plugin's test/model.test.ts.

import type { StatusState } from "@papote/plugin";
import type { KeyFound, ProviderPluginStatus, ProviderState, TierRow } from "./types.ts";

/** The provider's state on the shared vocabulary (`ui-status` gives it its tone and mark). */
export function stateLook(state: ProviderState): { state: StatusState; icon?: string } {
  switch (state) {
    case "available": return { state: "succeeded" };
    case "not-configured": return { state: "warning" };
    default: return { state: "idle" };
  }
}

/**
 * Where the key was found, on the shared vocabulary; a locked store keeps its lock. A key the
 * provider's API refused is failed, whatever its place; a missing one is not set up, no failure.
 */
export function keyLook(found: KeyFound, refused = false): { state: StatusState; icon?: string } {
  if (refused) return { state: "failed", icon: "key-round" };
  switch (found) {
    case "env":
    case "secret": return { state: "succeeded", icon: "key-round" };
    case "locked": return { state: "warning", icon: "lock" };
    default: return { state: "idle" };
  }
}

/** Whether a key was found, wherever. */
export const hasKey = (s: ProviderPluginStatus): boolean => s.key.found === "env" || s.key.found === "secret";

/** Whether the provider's API refused the key found (401 or 403 at the last detection). */
export const keyRefused = (s: ProviderPluginStatus): boolean => s.problem === "bad-key";

/** The model of new conversations on the provider: its balanced tier's (the provider's own default). */
export function defaultModel(s: ProviderPluginStatus): string | null {
  return s.tiers.find((t) => t.tier === "balanced")?.model ?? null;
}

/** A model's name for a person: its label in the list, else its id. */
export function modelLabel(s: ProviderPluginStatus, id: string): string {
  return s.models.find((m) => m.id === id)?.label ?? id;
}

/** How many of the models have a price Papote knows. */
export const pricedCount = (s: ProviderPluginStatus): number => s.models.filter((m) => m.price !== null).length;

/** Who chose a tier's model: the person, Papote's default, or the person's choice is no longer offered. */
export type Chosen = "you" | "papote" | "gone";

export function chosenBy(row: TierRow): Chosen {
  if (row.saved === null) return "papote";
  return row.saved === row.model ? "you" : "gone";
}

/** `columns` of the Dashboard's context, 1 to 4; 1 when it says none. */
export function columnsOf(context: unknown): number {
  const c = typeof context === "object" && context !== null ? (context as Record<string, unknown>).columns : undefined;
  return typeof c === "number" && Number.isInteger(c) && c >= 1 && c <= 4 ? c : 1;
}

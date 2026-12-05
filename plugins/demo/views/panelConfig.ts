// What the demo's Dashboard panel reads from its context and keeps in its settings, apart from the
// worker so tests run it plainly. The context comes from the Dashboard's view, and `config` from a
// file in the workspace that may come from git: both are untrusted, so every field is checked and
// anything else falls back to a default (wiki: Dashboard plugin › The slot).

import { reason } from "./reason.ts";

/** The dice a panel may roll, as the person picks them; its `config` is `{ dice }`. */
export const DICE_CHOICES = ["1d6", "2d6", "3d6", "1d20"] as const;
export type DiceChoice = (typeof DICE_CHOICES)[number];
export const DEFAULT_DICE: DiceChoice = "2d6";

/** A panel's settings, as saved with `saveConfig` and given back in `context.config`. */
export interface PanelConfig {
  dice: DiceChoice;
}

/** What the panel uses of `dashboard.panel`'s context. */
export interface PanelContext {
  config: PanelConfig;
}

export function isDiceChoice(value: unknown): value is DiceChoice {
  return typeof value === "string" && (DICE_CHOICES as readonly string[]).includes(value);
}

/** The saved settings; an unknown or missing `dice` is the default, and other keys are ignored. */
export function readConfig(config: unknown): PanelConfig {
  const dice = typeof config === "object" && config !== null ? (config as { dice?: unknown }).dice : undefined;
  return { dice: isDiceChoice(dice) ? dice : DEFAULT_DICE };
}

export function readContext(context: unknown): PanelContext {
  const c = typeof context === "object" && context !== null ? (context as Record<string, unknown>) : {};
  return { config: readConfig(c.config) };
}

/** The `roll` handler's arguments for a choice: `2d6` is `{ count: 2, sides: 6 }`. */
export function diceArgs(choice: DiceChoice): { count: number; sides: number } {
  const [count, sides] = choice.split("d").map(Number);
  return { count: count ?? 1, sides: sides ?? 6 };
}

/** Why a save failed, as the panel says it: the key of its words, and the host's reason when it gave one. */
export function saveFailure(error: unknown): { key: "saveRefused" | "saveNoHost" | "saveTimeout" | "saveFailed"; reason: string } {
  const code = typeof error === "object" && error !== null ? (error as { code?: unknown }).code : undefined;
  const why = reason(error);
  if (code === "refused") return { key: "saveRefused", reason: why };
  if (code === "no-host") return { key: "saveNoHost", reason: why };
  if (code === "timeout") return { key: "saveTimeout", reason: why };
  return { key: "saveFailed", reason: why };
}

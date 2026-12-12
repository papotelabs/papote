// Settings › General › Auto title's pure part (wiki: Conversations and agents › Auto title): what
// the model select offers (the three tiers, then each offered provider's models, as the agent chip
// lists them) and what a change's outcome is. No store here: the settings are generalSettings.ts's,
// the providers' models choices.ts's. The words are the card's (ui/settings/autoTitleStrings.ts).

import type { AgentModel } from "@bindings/AgentModel";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { GeneralSettingsView } from "@bindings/GeneralSettingsView";
import type { Tier } from "@bindings/Tier";
import { messageOf } from "./client";
import { providerLabel } from "./pame";
import { TIERS } from "./tiers";

/** The tier that writes a title when none is saved (the server's default). */
export const DEFAULT_AUTO_TITLE_TIER: Tier = "fast";

/** One option of the model select. */
export type AutoTitleModelOption =
  | { key: string; model: AgentModel; kind: "tier"; tier: Tier; isDefault: boolean }
  /** `provider` and `label` are display names; `offered` is false for the saved model no provider offers now. */
  | { key: string; model: AgentModel; kind: "exact"; provider: string; label: string; offered: boolean };

/** A model as one string, the select's value: no two models share one, whatever their ids hold. */
export function modelKey(model: AgentModel): string {
  return model.kind === "tier" ? `tier:${model.tier}` : `exact:${JSON.stringify([model.provider, model.model])}`;
}

/**
 * What the select offers: the tiers, cheapest first; every model of every provider offered now (none
 * until the options are known); and `current` too, marked as not offered, while it is an exact
 * model none of them has.
 */
export function autoTitleModelOptions(options: ChoiceOptions | null, current: AgentModel | null): AutoTitleModelOption[] {
  const list: AutoTitleModelOption[] = TIERS.map((tier) => {
    const model: AgentModel = { kind: "tier", tier };
    return { key: modelKey(model), model, kind: "tier", tier, isDefault: tier === DEFAULT_AUTO_TITLE_TIER };
  });
  for (const provider of options?.providers ?? []) {
    for (const m of provider.models) {
      const model: AgentModel = { kind: "exact", provider: provider.id, model: m.id };
      list.push({ key: modelKey(model), model, kind: "exact", provider: provider.label, label: m.label, offered: true });
    }
  }
  if (current?.kind === "exact") {
    const key = modelKey(current);
    if (!list.some((o) => o.key === key)) {
      list.push({ key, model: current, kind: "exact", provider: providerLabel(options, current.provider), label: current.model, offered: false });
    }
  }
  return list;
}

/** The model of the option the select answered, or null for a value it does not offer. */
export function modelOfKey(options: readonly AutoTitleModelOption[], key: string): AgentModel | null {
  return options.find((o) => o.key === key)?.model ?? null;
}

export type AutoTitleOutcome = { kind: "saved" } | { kind: "failed"; message: string };

/**
 * Runs one change (`setAutoTitle` or `setAutoTitleModel` of generalSettings.ts). A refusal (an exact
 * model no provider offers) is returned as the server said it.
 */
export async function saveAutoTitle(send: () => Promise<GeneralSettingsView>): Promise<AutoTitleOutcome> {
  try {
    await send();
    return { kind: "saved" };
  } catch (error: unknown) {
    return { kind: "failed", message: messageOf(error) };
  }
}

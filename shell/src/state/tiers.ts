// Settings › Providers & models › Tiers (wiki: Providers, Tiers): the card's state through
// `providers.tiers` and `providers.setTier`, and the pure readings of a `TiersView` it draws.
// Nothing is pushed: after a change the page is read again from the answer, and the Agents page is
// told (`tiersVersion`) so its "asks for Balanced → …" lines are listed again.

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { ProviderTiers } from "@bindings/ProviderTiers";
import type { Tier } from "@bindings/Tier";
import type { TierRow } from "@bindings/TierRow";
import type { TiersView } from "@bindings/TiersView";
import { createSignal } from "solid-js";
import { createStore } from "solid-js/store";
import { modelLabel, providerOf } from "./pame";
import { pt } from "./providerStrings";
import { withoutTrailing } from "./trimEnd";

/** The three tiers, in the order the card lists them. */
export const TIERS: readonly Tier[] = ["fast", "balanced", "best"];

const [version, setVersion] = createSignal(0);
/** Counts the changes of a tier's mapping; Settings › Agents lists its rows again when it moves. */
export const tiersVersion = version;
export function tiersChanged(): void {
  setVersion((v) => v + 1);
}

/** The tier being saved. */
export interface TierBusy {
  provider: string;
  tier: Tier;
}

export interface TiersPageState {
  status: "loading" | "ready" | "error";
  error: string | null;
  view: TiersView | null;
  busy: TierBusy | null;
  /** What the last change failed with; cleared by the next one. */
  actionError: (TierBusy & { message: string }) | null;
}

export interface TiersDeps {
  list: () => Promise<TiersView>;
  setTier: (provider: string, tier: Tier, model: string | null) => Promise<TiersView>;
  /** After a change was saved: the Agents page is told. */
  changed: () => void;
  messageOf: (error: unknown) => string;
}

export interface TiersPage {
  state: TiersPageState;
  load: () => void;
  /** Maps `tier` of `provider` to `model`; null: back to Papote's default. */
  set: (provider: string, tier: Tier, model: string | null) => void;
}

/** The card's state and actions. A late answer to an older call never overwrites a newer one. */
export function createTiersPage(deps: TiersDeps): TiersPage {
  const [state, setState] = createStore<TiersPageState>({ status: "loading", error: null, view: null, busy: null, actionError: null });
  let latest = 0;

  const load = () => {
    const ticket = ++latest;
    setState({ status: "loading", error: null });
    deps.list().then(
      (view) => { if (ticket === latest) setState({ status: "ready", error: null, view }); },
      (error: unknown) => { if (ticket === latest) setState({ status: "error", error: deps.messageOf(error) }); },
    );
  };

  const set = (provider: string, tier: Tier, model: string | null) => {
    if (state.busy !== null) return;
    const ticket = ++latest;
    setState({ busy: { provider, tier }, actionError: null });
    deps.setTier(provider, tier, model).then(
      (view) => {
        setState({ busy: null });
        if (ticket === latest) setState({ status: "ready", error: null, view });
        deps.changed();
      },
      (error: unknown) => { setState({ busy: null, actionError: { provider, tier, message: deps.messageOf(error) } }); },
    );
  };

  return { state, load, set };
}

/* ---------- Readings of a view ---------- */

export function tierName(tier: Tier): string {
  return pt(`tiers.${tier}`);
}

/** The model's display name where the provider offers it, else its id. */
function nameOf(options: ChoiceOptions | null, provider: string, model: string): string {
  return modelLabel(options, provider, model);
}

/** Whether the person's saved model is one the provider no longer offers (the options being known). */
export function savedIsGone(options: ChoiceOptions | null, provider: string, row: TierRow): boolean {
  if (row.saved === null || options === null) return false;
  const offered = providerOf(options, provider)?.models ?? [];
  return !offered.some((m) => m.id === row.saved);
}

/**
 * The select's options: "Default: <model>" (value ""), the provider's models, and the saved model
 * too, marked as not offered, while it is no longer one of them.
 */
export function tierChoices(options: ChoiceOptions | null, provider: ProviderTiers, row: TierRow): { value: string; label: string }[] {
  const models = providerOf(options, provider.provider)?.models ?? [];
  const def = row.suggested === null ? pt("tiers.defaultNone") : pt("tiers.defaultOption", { model: nameOf(options, provider.provider, row.suggested) });
  const list = [{ value: "", label: def }, ...models.map((m) => ({ value: m.id, label: m.label }))];
  if (row.saved !== null && !models.some((m) => m.id === row.saved)) {
    list.push({ value: row.saved, label: pt("tiers.gone", { model: row.saved }) });
  }
  return list;
}

/** The line under a tier: whose choice runs, or what stands in for an unmapped one. */
export function tierNote(options: ChoiceOptions | null, provider: ProviderTiers, row: TierRow): string {
  if (row.model === null) {
    return row.standsIn === null ? pt("tiers.unmapped") : pt("tiers.standsIn", { tier: tierName(row.standsIn) });
  }
  if (row.saved !== null && savedIsGone(options, provider.provider, row)) return pt("tiers.goneNote", { model: row.saved });
  return row.saved === null ? pt("tiers.byDefault") : pt("tiers.saved");
}

/** The failed change's line. */
export function tierErrorLine(provider: string, tier: Tier, message: string): string {
  return pt("tiers.failed", { tier: tierName(tier), provider, error: withoutTrailing(message.trim(), ".") });
}

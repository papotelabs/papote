// Settings › Providers & models (wiki: Providers, "Settings › Providers & models: the provider
// list and Detect"): the page's state, its three methods (`providers.list` on open, `providers.detect`,
// `providers.setDefault`) and the pure readings of a `ProvidersView` the page draws. Nothing is
// pushed: after Detect or a change of default the agent chip's options are listed again
// (`loadChoices`), so every chip follows at once.

import type { ForcedBy } from "@bindings/ForcedBy";
import type { ProviderKind } from "@bindings/ProviderKind";
import type { ProviderState } from "@bindings/ProviderState";
import type { ProviderStatus } from "@bindings/ProviderStatus";
import type { ProvidersView } from "@bindings/ProvidersView";
import { createStore } from "solid-js/store";
import { withoutTrailing } from "./trimEnd";
import { formatPast } from "./outside";
import { pt, type ProviderStringKey } from "./providerStrings";

/** What is running: Detect, or a change of the default (`provider` null: back to automatic). */
export type ProvidersBusy = { kind: "detect" } | { kind: "default"; provider: string | null };

export interface ProvidersPageState {
  /** The first list: loading until it answers; `error` when it failed and nothing is shown. A reload keeps `ready`. */
  status: "loading" | "ready" | "error";
  /** Why the last list failed (with a view shown, the page keeps it). */
  error: string | null;
  view: ProvidersView | null;
  busy: ProvidersBusy | null;
  /** What the last Detect or change of default failed with; cleared by the next one. */
  actionError: { kind: ProvidersBusy["kind"]; message: string } | null;
}

/** The calls the page makes, so the tests can answer them. */
export interface ProvidersDeps {
  list: () => Promise<ProvidersView>;
  detect: () => Promise<ProvidersView>;
  setDefault: (provider: string | null) => Promise<ProvidersView>;
  /** After a view changed the engine's providers: the chip's options listed again. */
  changed: () => void;
  messageOf: (error: unknown) => string;
}

export interface ProvidersPage {
  state: ProvidersPageState;
  /** `providers.list`: on open, on Try again and on each reconnection. */
  load: () => void;
  detect: () => void;
  /** Saves `provider` as the default, or clears it with null. */
  setDefault: (provider: string | null) => void;
}

/**
 * The page's state and actions. A late list answer never overwrites a view a newer action gave,
 * and an action never drops a list in flight: one that fails leaves the list to answer.
 */
export function createProvidersPage(deps: ProvidersDeps): ProvidersPage {
  const [state, setState] = createStore<ProvidersPageState>({ status: "loading", error: null, view: null, busy: null, actionError: null });
  /** Bumped by each `load`: only the newest list answers. */
  let listTicket = 0;
  /** Bumped by each view an action gives: a list asked before it is older. */
  let actionViews = 0;

  const load = () => {
    const ticket = ++listTicket;
    const since = actionViews;
    // A reload (Try again, a reconnection) keeps the view shown, and Detect usable, while it runs.
    if (state.view === null) setState({ status: "loading", error: null });
    deps.list().then(
      (view) => {
        if (ticket !== listTicket) return;
        if (since === actionViews) setState({ status: "ready", error: null, view });
        else setState({ status: "ready", error: null });
      },
      (error: unknown) => {
        if (ticket !== listTicket) return;
        // With a view shown, the page keeps it: the next reconnection or action lists again.
        setState({ status: state.view === null ? "error" : "ready", error: deps.messageOf(error) });
      },
    );
  };

  const act = (busy: ProvidersBusy, call: () => Promise<ProvidersView>) => {
    if (state.busy !== null) return;
    setState({ busy, actionError: null });
    call().then(
      (view) => {
        actionViews += 1;
        setState({ busy: null, status: "ready", error: null, view });
        deps.changed();
      },
      (error: unknown) => { setState({ busy: null, actionError: { kind: busy.kind, message: deps.messageOf(error) } }); },
    );
  };

  return {
    state,
    load,
    detect: () => { act({ kind: "detect" }, deps.detect); },
    setDefault: (provider) => { act({ kind: "default", provider }, () => deps.setDefault(provider)); },
  };
}

/* ---------- Readings of a view ---------- */

export function stateLabel(state: ProviderState): string {
  return pt(`state.${state}` satisfies ProviderStringKey);
}

export function kindLabel(kind: ProviderKind): string {
  return pt(`kind.${kind}` satisfies ProviderStringKey);
}

/** The models a row names: the chip's, or for a found but not supported provider the names it reported. */
export function modelNames(row: ProviderStatus): string[] {
  return row.models.length > 0 ? row.models.map((m) => m.label) : row.detectedModels;
}

/** Those names as one list in the locale ("Opus, Sonnet, Haiku"); null when there are none. */
export function modelsText(row: ProviderStatus, locale?: string): string | null {
  const names = modelNames(row);
  return names.length === 0 ? null : new Intl.ListFormat(locale, { style: "short", type: "unit" }).format(names);
}

/** Why the default row is the default, unless it only repeats how it was found (Claude Code's does). */
export function reasonLine(row: ProviderStatus): string | null {
  const reason = row.isDefault ? row.defaultReason : null;
  return reason === null || reason === row.detail ? null : reason;
}

/** The variable each key-based provider reads first, before its plugin's secret. */
const KEY_VARIABLES: Readonly<Record<string, string>> = {
  anthropic: "ANTHROPIC_API_KEY",
  openai: "OPENAI_API_KEY",
  mistral: "MISTRAL_API_KEY",
  mammouth: "MAMMOUTH_API_KEY",
};

/**
 * What to do about a row's problem, under its detail; null when the detail says enough (a missing
 * key or `claude` is the "No AI provider found" dialog's advice, state/noProvider.ts `howKey`).
 */
export function adviceLine(row: ProviderStatus): string | null {
  if (row.problem === null) return null;
  switch (row.problem) {
    case "bad-key": {
      const variable = KEY_VARIABLES[row.id];
      return variable === undefined
        ? pt("advice.bad-key.noVariable", { provider: row.label })
        : pt("advice.bad-key", { variable, provider: row.label });
    }
    case "not-found":
      return row.id === "ollama" ? pt("advice.ollama.notFound") : null;
    case "too-old":
    case "not-signed-in":
    case "check-failed":
    case "no-key":
      return null;
  }
}

/** Make default is offered on an available row that is not already the person's choice (disabled while forced). */
export function offersMakeDefault(view: ProvidersView, row: ProviderStatus): boolean {
  return row.state === "available" && view.savedDefault !== row.id;
}

/** Automatic is offered while the person has a saved default (disabled while forced). */
export function offersAutomatic(view: ProvidersView): boolean {
  return view.savedDefault !== null;
}

/** A message put inside one of our sentences, without its own full stop (ours ends it). */
function clause(message: string): string {
  return withoutTrailing(message.trim(), ".");
}

/** The failed action's line. */
export function actionErrorLine(error: { kind: ProvidersBusy["kind"]; message: string }): string {
  return pt(error.kind === "detect" ? "detect.failed" : "default.failed", { error: clause(error.message) });
}

/** Why the list could not be had. */
export function listErrorLine(message: string | null): string {
  return pt("list.error", { error: clause(message ?? "") });
}

/** Why neither button applies: the force in effect, in the person's words. */
export function forcedLine(forcedBy: ForcedBy | null): string | null {
  return forcedBy === null ? null : pt(`forced.${forcedBy}` satisfies ProviderStringKey);
}

function labelOf(view: ProvidersView, id: string): string {
  return view.providers.find((p) => p.id === id)?.label ?? id;
}

/** The line on the default for new conversations: forced, automatic, or the person's choice. */
export function choiceLine(view: ProvidersView): string {
  if (view.forcedBy !== null) {
    const used = view.providers.find((p) => p.isDefault);
    return pt("choice.forced", { provider: used?.label ?? view.forcedBy });
  }
  return view.savedDefault === null ? pt("choice.automatic") : pt("choice.saved", { provider: labelOf(view, view.savedDefault) });
}

/** "Your default, Anthropic, is not available now; Claude Code is used", while that holds. */
export function unavailableDefaultLine(view: ProvidersView): string | null {
  const saved = view.savedDefault;
  if (saved === null || view.forcedBy !== null) return null;
  const used = view.providers.find((p) => p.isDefault);
  if (used === undefined || used.id === saved) return null;
  return pt("choice.unavailable", { saved: labelOf(view, saved), used: used.label });
}

/** "Last detected 14:02 · …", or that no detection has ended yet. `at` in milliseconds. */
export function detectedLine(at: number | null, now: number = Date.now(), locale?: string): string {
  if (at === null) return pt("detect.never");
  return pt("detect.at", { when: formatPast(at, now, locale) });
}

// Settings › Providers & models (wiki: Providers, "Settings › Providers & models: the provider
// list and Detect"): the page's state, its four methods (`providers.list` on open, `providers.detect`,
// `providers.setDefault`, `providers.setKey`) and the pure readings of a `ProvidersView` the page
// draws. Nothing is pushed: after Detect, a change of default or of a key the agent chip's options
// are listed again (`loadChoices`), so every chip follows at once. A key is never kept here.

import type { ForcedBy } from "@bindings/ForcedBy";
import type { ProviderKeyStatus } from "@bindings/ProviderKeyStatus";
import type { ProviderKind } from "@bindings/ProviderKind";
import type { ProviderState } from "@bindings/ProviderState";
import type { ProviderStatus } from "@bindings/ProviderStatus";
import type { ProvidersView } from "@bindings/ProvidersView";
import { batch } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import { withoutTrailing } from "./trimEnd";
import { formatPast } from "./outside";
import { pt, type ProviderStringKey } from "./providerStrings";

/**
 * What is running: Detect, a change of the default (`provider` null: back to automatic), or a
 * provider's API key saved or removed (`remove`).
 */
export type ProvidersBusy =
  | { kind: "detect" }
  | { kind: "default"; provider: string | null }
  | { kind: "key"; provider: string; remove: boolean };

/** The actions whose failure the page says above the list; a key's is said on its row. */
export type PageActionKind = "detect" | "default";

/** Why saving or removing `provider`'s key failed, on its row. Never holds the key. */
export interface KeyError {
  provider: string;
  remove: boolean;
  message: string;
}

export interface ProvidersPageState {
  /** The first list: loading until it answers; `error` when it failed and nothing is shown. A reload keeps `ready`. */
  status: "loading" | "ready" | "error";
  /** Why the last list failed (with a view shown, the page keeps it). */
  error: string | null;
  view: ProvidersView | null;
  busy: ProvidersBusy | null;
  /** What the last Detect or change of default failed with; cleared by the next action. */
  actionError: { kind: PageActionKind; message: string } | null;
  /** What the last save or removal of a key failed with; cleared by the next action. */
  keyError: KeyError | null;
  /** The last key saved or removed (`remove`), for its row's note; cleared by the next action. */
  keyDone: { provider: string; remove: boolean } | null;
}

/** The calls the page makes, so the tests can answer them. */
export interface ProvidersDeps {
  list: () => Promise<ProvidersView>;
  detect: () => Promise<ProvidersView>;
  setDefault: (provider: string | null) => Promise<ProvidersView>;
  /** `providers.setKey`: saves `provider`'s API key in the secret store, or removes it (`null`). */
  setKey: (provider: string, key: string | null) => Promise<ProvidersView>;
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
  /**
   * Saves `provider`'s API key, or removes the saved one with null. Answers whether it was done:
   * false when it failed (said in `keyError`) or another action was running. The key is passed
   * on, never kept.
   */
  setKey: (provider: string, key: string | null) => Promise<boolean>;
}

/**
 * The page's state and actions. A late list answer never overwrites a view a newer action gave,
 * and an action never drops a list in flight: one that fails leaves the list to answer. A new
 * view is reconciled by provider id, so a row stays the same row (its focus, its field) when only
 * its words change.
 */
export function createProvidersPage(deps: ProvidersDeps): ProvidersPage {
  const [state, setState] = createStore<ProvidersPageState>({
    status: "loading", error: null, view: null, busy: null, actionError: null, keyError: null, keyDone: null,
  });
  /** Bumped by each `load`: only the newest list answers. */
  let listTicket = 0;
  /** Bumped by each view an action gives: a list asked before it is older. */
  let actionViews = 0;

  // A copy: the store never writes into the answer it was given.
  const showView = (view: ProvidersView) => { setState("view", reconcile(structuredClone(view), { key: "id" })); };

  const load = () => {
    const ticket = ++listTicket;
    const since = actionViews;
    // A reload (Try again, a reconnection) keeps the view shown, and Detect usable, while it runs.
    if (state.view === null) setState({ status: "loading", error: null });
    deps.list().then(
      (view) => {
        if (ticket !== listTicket) return;
        batch(() => {
          if (since === actionViews) showView(view);
          setState({ status: "ready", error: null });
        });
      },
      (error: unknown) => {
        if (ticket !== listTicket) return;
        // With a view shown, the page keeps it: the next reconnection or action lists again.
        setState({ status: state.view === null ? "error" : "ready", error: deps.messageOf(error) });
      },
    );
  };

  const act = (busy: ProvidersBusy, call: () => Promise<ProvidersView>): Promise<boolean> => {
    if (state.busy !== null) return Promise.resolve(false);
    setState({ busy, actionError: null, keyError: null, keyDone: null });
    return call().then(
      (view) => {
        actionViews += 1;
        batch(() => {
          showView(view);
          setState({ busy: null, status: "ready", error: null, keyDone: busy.kind === "key" ? { provider: busy.provider, remove: busy.remove } : null });
        });
        deps.changed();
        return true;
      },
      (error: unknown) => {
        const message = deps.messageOf(error);
        if (busy.kind === "key") setState({ busy: null, keyError: { provider: busy.provider, remove: busy.remove, message } });
        else setState({ busy: null, actionError: { kind: busy.kind, message } });
        return false;
      },
    );
  };

  return {
    state,
    load,
    detect: () => { void act({ kind: "detect" }, deps.detect); },
    setDefault: (provider) => { void act({ kind: "default", provider }, () => deps.setDefault(provider)); },
    setKey: (provider, key) => act({ kind: "key", provider, remove: key === null }, () => deps.setKey(provider, key)),
  };
}

/* ---------- Readings of a view ---------- */

export function stateLabel(state: ProviderState): string {
  return pt(`state.${state}` satisfies ProviderStringKey);
}

export function kindLabel(kind: ProviderKind): string {
  return pt(`kind.${kind}` satisfies ProviderStringKey);
}

/** The models a row names: the chip's, or for an unsupported provider the names it reported. */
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
export function actionErrorLine(error: { kind: PageActionKind; message: string }): string {
  return pt(error.kind === "detect" ? "detect.failed" : "default.failed", { error: clause(error.message) });
}

/** A row's failed save or removal of its key. */
export function keyErrorLine(error: KeyError): string {
  return pt(error.remove ? "key.removeFailed" : "key.saveFailed", { error: clause(error.message) });
}

/**
 * Where an API provider's key comes from, never the key: its variable (which wins over a saved
 * key), a key saved in Papote, none, or not known while the secret store is locked.
 */
export function keySourceLine(key: ProviderKeyStatus): string {
  const variable = key.variable;
  if (key.variableSet) return pt(key.saved === true ? "key.fromVariableOverSaved" : "key.fromVariable", { variable });
  if (key.saved === true) return pt("key.fromSaved");
  return pt(key.saved === null ? "key.unknown" : "key.none", { variable });
}

/** The key's field is offered when the store can be written: not while it is locked. */
export function offersKeyField(key: ProviderKeyStatus): boolean {
  return key.saved !== null;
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

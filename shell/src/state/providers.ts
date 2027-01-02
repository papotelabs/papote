// Settings › Providers & models (wiki: Providers, "Settings › Providers & models: the provider
// list and Detect"): the page's state, its three methods (`providers.list` on open, `providers.detect`,
// `providers.setDefault`) and the pure readings of a `ProvidersView` the page draws. The server
// pushes the whole list after every applied change (`providers.changed`, the sender's own Detect
// or default included), which the page takes (`take`) and which lists the agent chip's options
// again app-wide (state/providersFollow.ts), so every chip follows at once.

import type { ForcedBy } from "@bindings/ForcedBy";
import type { ProviderKind } from "@bindings/ProviderKind";
import type { ProviderState } from "@bindings/ProviderState";
import type { ProviderStatus } from "@bindings/ProviderStatus";
import type { ProvidersView } from "@bindings/ProvidersView";
import { createStore } from "solid-js/store";
import type { TopicState } from "../api/topics";
import { withoutTrailing } from "./trimEnd";
import { formatPast } from "./outside";
import { problemOf } from "./providerProblem";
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
  messageOf: (error: unknown) => string;
}

export interface ProvidersPage {
  state: ProvidersPageState;
  /** `providers.list`: on open, on Retry and on each reconnection. */
  load: () => void;
  detect: () => void;
  /** Saves `provider` as the default, or clears it with null. */
  setDefault: (provider: string | null) => void;
  /** A list the server pushed (`providers.changed`): shown at once, newer than any answer on its way. */
  take: (view: ProvidersView) => void;
}

/**
 * The page's state and actions. A late list answer never overwrites a view a newer action or
 * push gave, and an action never drops a list in flight: one that fails leaves the list to answer.
 * A push also wins over the answer of an action running when it came: the server tells its
 * changes in the order applied, so the answer can only be as new as the push, or older (another
 * window's change applied after this one's, before its answer left). The action still ends on its
 * answer, so Detect and Make default come back either way.
 */
export function createProvidersPage(deps: ProvidersDeps): ProvidersPage {
  const [state, setState] = createStore<ProvidersPageState>({ status: "loading", error: null, view: null, busy: null, actionError: null });
  /** Bumped by each `load`: only the newest list answers. */
  let listTicket = 0;
  /** Bumped by each view an action or a push gives: a list or an action started before it is older. */
  let newerViews = 0;

  const load = () => {
    const ticket = ++listTicket;
    const since = newerViews;
    // A reload (Retry, a reconnection) keeps the view shown, and Detect usable, while it runs.
    if (state.view === null) setState({ status: "loading", error: null });
    deps.list().then(
      (view) => {
        if (ticket !== listTicket) return;
        if (since === newerViews) setState({ status: "ready", error: null, view });
        else setState({ status: "ready", error: null });
      },
      (error: unknown) => {
        if (ticket !== listTicket) return;
        // With a view shown, the page keeps it: the next reconnection or action lists again.
        setState({ status: state.view === null ? "error" : "ready", error: deps.messageOf(error) });
      },
    );
  };

  const show = (view: ProvidersView) => {
    newerViews += 1;
    setState({ status: "ready", error: null, view });
  };

  const act = (busy: ProvidersBusy, call: () => Promise<ProvidersView>) => {
    if (state.busy !== null) return;
    const since = newerViews;
    setState({ busy, actionError: null });
    call().then(
      (view) => {
        if (since === newerViews) show(view);
        setState({ busy: null });
      },
      (error: unknown) => { setState({ busy: null, actionError: { kind: busy.kind, message: deps.messageOf(error) } }); },
    );
  };

  return {
    state,
    load,
    detect: () => { act({ kind: "detect" }, deps.detect); },
    setDefault: (provider) => { act({ kind: "default", provider }, () => deps.setDefault(provider)); },
    take: show,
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
 * Why a row is not configured, as a plain sentence of ours chosen on its `problem` (the server's
 * `detail` is for a tooltip or a second line); null for a row with no problem. A provider reached
 * over HTTP that was not found (Ollama) is not running; one that runs with no model pulled is
 * `no-model` (providerProblem.ts). A program that was not found is not installed. `locked`: the
 * key's variable is not set and the secret store is locked, so whether a key is saved there is not
 * known.
 */
export function problemLine(row: ProviderStatus): string | null {
  const problem = problemOf(row);
  if (problem === null) return null;
  const local = problem === "not-found" && row.kind === "api";
  return pt(local ? "problem.not-found.api" : (`problem.${problem}` satisfies ProviderStringKey), { provider: row.label });
}

/**
 * The server's `detail`, when it still tells something the sentence does not: how an available
 * row was found (its version and path), the version found too old, why a check or a key failed,
 * why a local server did not answer. Null when the sentence says it all (no key set anywhere, the
 * secret store locked, a program not found, not signed in, no model pulled): the detail is its
 * tooltip.
 */
export function detailLine(row: ProviderStatus): string | null {
  const problem = problemOf(row);
  if (problem === "not-found") return row.kind === "api" ? row.detail : null;
  return problem === "no-key" || problem === "locked" || problem === "not-signed-in" || problem === "no-model" ? null : row.detail;
}

/** The plugins added to the workspace shown, where a provider's key is set: null while they are listed, `unknown` when they could not be. */
export type AddedPlugins = ReadonlySet<string> | "unknown" | null;

/** {@link AddedPlugins} from the plugins topic's status and, once it has data, the ids added. */
export function addedPlugins(status: TopicState<unknown>["status"], added: readonly string[] | undefined): AddedPlugins {
  if (added !== undefined) return new Set(added);
  return status === "error" ? "unknown" : null;
}

/**
 * What to do about a row's problem, in a short sentence under it; null when its one action says
 * enough (a missing key: Set the API key; a locked store: Unlock).
 */
export function adviceLine(row: ProviderStatus): string | null {
  const problem = problemOf(row);
  if (problem === null) return null;
  switch (problem) {
    case "bad-key": {
      const variable = KEY_VARIABLES[row.id];
      return variable === undefined
        ? pt("advice.bad-key.noVariable", { provider: row.label })
        : pt("advice.bad-key", { variable, provider: row.label });
    }
    case "not-found":
      if (row.id === "ollama") return pt("advice.ollama.notFound");
      return row.kind === "outside-agent" ? pt("advice.not-found") : null;
    case "no-model":
      return pt("advice.ollama.noModel");
    case "too-old":
    case "not-signed-in":
    case "check-failed":
      return row.kind === "outside-agent" ? pt(`advice.${problem}` satisfies ProviderStringKey) : null;
    case "no-key":
    case "locked":
      return null;
  }
}

/** A row's one fixing action: where its key is set, Unlock the secret store, or Detect again. */
export type RowFix = { kind: "key"; plugin: string } | { kind: "unlock"; secret: string } | { kind: "detect" };

/**
 * The one action on a row that fixes its problem: for a key, where it is set (the provider's own
 * plugin, which has its id); for a key the locked secret store hides, Unlock (its plugin's secret
 * `apiKey` is the one wanted); for a program or a local server the person installs, starts or
 * signs in to elsewhere, the page's Detect again. Null for a row with no problem.
 */
export function rowFix(row: ProviderStatus): RowFix | null {
  const problem = problemOf(row);
  if (problem === null) return null;
  if (problem === "locked") return { kind: "unlock", secret: `secret:${row.id}/apiKey` };
  return problem === "no-key" || problem === "bad-key" ? { kind: "key", plugin: row.id } : { kind: "detect" };
}

/**
 * Whether the secret store going from `before` to `now` calls for a Detect: it was unlocked
 * while the view shows a row whose key it hid. The server re-checks the Anthropic key alone after
 * an unlock (anthropic_key_watch.rs), and pushes that list (`providers.changed`); the keys of
 * OpenAI, Mistral and Mammouth are read at Detect only.
 */
export function detectAfterUnlock(before: boolean | undefined, now: boolean | undefined, view: ProvidersView | null): boolean {
  return before === true && now === false && (view?.providers.some((p) => p.problem === "locked") ?? false);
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

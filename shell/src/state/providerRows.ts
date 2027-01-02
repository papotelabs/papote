// Providers that are listed but cannot run a turn (no key, a key the API refused, a command not
// found), as the agent chip's panel and the composer say them. The engine's choices offer only
// the providers that can run, so these come from `providers.list`, the Settings page's rows: read
// when a chip is shown or opened and on each `hello`, and taken whole from each `providers.changed`
// (state/providersFollow.ts). Pure readings below; the store is the only state.

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { ProviderStatus } from "@bindings/ProviderStatus";
import type { ProvidersView } from "@bindings/ProvidersView";
import { createStore } from "solid-js/store";
import { connection } from "./client";
import { latestAnswer } from "./latest";
import { problemOf } from "./providerProblem";
import { pt, type ProviderStringKey } from "./providerStrings";

/** The last `providers.list`; null until one answered (or while the server cannot answer it). */
export const [providerRows, setProviderRows] = createStore<{ view: ProvidersView | null }>({ view: null });

const rowsAnswer = latestAnswer();

/** Reads the provider rows again; the last asked wins, and a failure keeps the rows held. */
export function loadProviderRows(): void {
  void rowsAnswer.run(
    () => connection.request("providers.list", {}),
    (view) => { setProviderRows({ view }); },
  );
}

/** The list the server pushed (`providers.changed`): newer than any `providers.list` still on its way. */
export function takeProviderRows(view: ProvidersView): void {
  rowsAnswer.supersede();
  setProviderRows({ view });
}

/** The rows again on each `hello`: the sidecar may have started with another environment. */
connection.onReady(loadProviderRows);

/** Why a row cannot run, in a few words: "no API key", "key refused", "not found"; Ollama's "not running" or "no model". */
export function whyUnusable(row: ProviderStatus): string {
  const problem = problemOf(row);
  if (problem === null) return pt("unusable.why.unknown");
  if (problem === "not-found" && row.id === "ollama") return pt("unusable.why.notRunning");
  return pt(`unusable.why.${problem}` satisfies ProviderStringKey);
}

/** The rows to list as unavailable in the panel's Provider row: not set up, and not offered by the engine. */
export function unusableRows(options: ChoiceOptions | null, view: ProvidersView | null): ProviderStatus[] {
  if (options === null || view === null) return [];
  return view.providers.filter((row) => row.state === "not-configured" && !options.providers.some((p) => p.id === row.id));
}

/** What the composer says when the conversation's provider cannot run: its name and why. */
export interface UnusableNotice {
  label: string;
  why: string;
}

/** The notice for `provider`, or null when its row says it can run (or is not known). */
export function unusableNotice(view: ProvidersView | null, provider: string): UnusableNotice | null {
  const row = view?.providers.find((p) => p.id === provider);
  if (row === undefined || row.state !== "not-configured") return null;
  return { label: row.label, why: whyUnusable(row) };
}

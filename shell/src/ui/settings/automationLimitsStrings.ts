// Settings › General › Automations' words (wiki: Automated notes › Limits), as autoTitleStrings.ts:
// the shell's English catalogue for this card, values put in by name.

import { catalogue } from "../../state/catalog";

const EN = {
  title: "Automations",
  intro: "Agents that a plugin runs on its own, on a schedule: an automated note of the Dashboard. Each run is a conversation nobody watches.",
  "concurrency.label": "Runs at once",
  "concurrency.hint": "{min} to {max}, across all of Papote; {default} by default. A lower number never stops a run that is going on.",
  "kept.label": "Runs kept per automation",
  "kept.hint": "{min} to {max}; {default} by default. Older runs are removed, from each automation's next run.",
  unit: "runs",
  invalid: "Enter a whole number from {min} to {max}. It stays {current} until then.",
  loading: "Reading the settings…",
  loadFailed: "Could not read these settings: {message}",
  retry: "Try again",
} as const;

export type AutomationLimitsKey = keyof typeof EN;

/** The text of `key`, with `{name}` put in from `values`. */
export const alt = catalogue(EN).t;

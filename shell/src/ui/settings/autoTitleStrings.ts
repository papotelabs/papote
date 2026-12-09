// Settings › General › Auto title's words, as newWorkspacesStrings.ts: the shell's English catalogue
// for this card. The tiers' names are providerStrings.ts's (state/tiers.ts `tierName`).

import { catalogue } from "../../state/catalog";

const EN = {
  title: "Auto title",
  "switch.label": "Name new conversations automatically",
  "switch.hint": "After the first message, a small, cheap model suggests a short title.",
  "model.label": "Model",
  "model.hint": "A tier uses the model mapped to it on the conversation's provider. An exact model writes every title, whatever the provider.",
  "model.off": "Not used while new conversations are not named automatically.",
  "model.tiers": "Tier",
  "model.exacts": "Exact model",
  "model.tierDefault": "{tier} (default)",
  "model.exact": "{provider}: {model}",
  "model.gone": "{provider}: {model} (not offered now)",
  loading: "Reading the setting…",
  loadFailed: "Could not read this setting: {message}",
  retry: "Try again",
} as const;

export type AutoTitleKey = keyof typeof EN;

/** The text of `key`, with `{name}` put in from `values`. */
export const att = catalogue(EN).t;

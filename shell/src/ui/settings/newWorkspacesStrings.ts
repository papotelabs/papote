// Settings › General › New workspaces' words (mockup generic/settings-general.html), as
// logSettingsStrings.ts: the shell's English catalogue for this card.

import { catalogue } from "../../state/catalog";

const EN = {
  title: "New workspaces",
  intro: "When a conversation on Home needs files, the Assistant creates a workspace for it, at once, and goes on in it.",
  label: "New workspaces go in",
  browse: "Browse…",
  hint: "Where the Assistant makes the folder of a workspace it creates, or clones into.",
  useDefault: "Use default",
  loading: "Reading the setting…",
  loadFailed: "Could not read this setting: {message}",
  retry: "Retry",
} as const;

export type NewWorkspacesKey = keyof typeof EN;

/** The text of `key`, with `{name}` put in from `values`. */
export const nwt = catalogue(EN).t;

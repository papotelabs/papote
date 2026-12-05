// Settings › General › New workspaces' words (mockup generic/settings-general.html), as
// logSettingsStrings.ts: the shell's English catalogue for this card.

const EN = {
  title: "New workspaces",
  intro: "When a conversation on Home needs files, the Assistant creates a workspace for it, at once, and goes on in it.",
  label: "New workspaces go in",
  browse: "Browse…",
  hint: "Where the Assistant makes the folder of a workspace it creates, or clones into.",
  save: "Save",
  saving: "Saving…",
  useDefault: "Use default",
  saved: "Saved.",
  defaulted: "Back to the default folder.",
  unchanged: "Nothing to save: this is the folder in use.",
  loading: "Reading the setting…",
  loadFailed: "Could not read this setting: {message}",
  retry: "Try again",
} as const;

export type NewWorkspacesKey = keyof typeof EN;

export function nwt(key: NewWorkspacesKey, values: Record<string, string> = {}): string {
  return EN[key].replace(/\{(\w+)\}/g, (whole, name: string) => values[name] ?? whole);
}

// Settings › This workspace › Claude Code's words, as commandSettingsStrings.ts: the shell's English
// catalogue for this card, values put in by name, numbers in the locale.

const EN = {
  title: "Claude Code",
  intro: "How long Claude Code may take to start or stay silent, and how many of its processes run at once.",
  "claudeStartSeconds.label": "Start timeout",
  "claudeStartSeconds.hint": "A start that sends no first message in this time fails as unavailable.",
  "claudeIdleMinutes.label": "Silence timeout",
  "claudeIdleMinutes.hint": "A running segment that prints nothing for this long, with no Papote call running, is stopped.",
  "claudeMaxProcesses.label": "Processes at once",
  "claudeMaxProcesses.hint": "The next segment waits for a free place.",
  range: "{min} to {max}. Default {default}.",
  reset: "Reset to default",
  resetLabel: "Reset {field} to its default",
  save: "Save",
  saving: "Saving…",
  saved: "Saved.",
  unchanged: "Nothing to save: these are the values in use.",
  failed: "The Claude Code settings were not saved: {error}",
  note: "Kept on this computer, in Papote's own database (SQLite), not in the workspace's files in git. A change applies to the next segment.",
} as const;

export type ClaudeSettingsKey = keyof typeof EN;

/** The text of `key`, with `{name}` put in from `values` (numbers in the locale). */
export function cls(key: ClaudeSettingsKey, values: Record<string, string | number> = {}, locale?: string): string {
  return EN[key].replace(/\{(\w+)\}/g, (whole, name: string) => {
    const value = values[name];
    if (value === undefined) return whole;
    return typeof value === "number" ? value.toLocaleString(locale ?? "en-US") : value;
  });
}

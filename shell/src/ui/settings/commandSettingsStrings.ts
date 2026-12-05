// Settings › This workspace › Commands' words, as logSettingsStrings.ts: the shell's English
// catalogue for this card, values put in by name, numbers in the locale.

const EN = {
  "main.title": "Commands",
  "main.intro": "The limits of the command tool the agent runs programs with, and how long its saved output is kept.",
  "advanced.title": "Command output limits",
  "advanced.hint": "{n} limits of the command tool",
  "commandTimeoutSeconds.label": "Run timeout",
  "commandTimeoutSeconds.hint": "How long a run may take when the call names no timeout.",
  "commandOutputsKeepDays.label": "Keep saved output for",
  "commandOutputsKeepDays.hint": "Older saved outputs are removed; their ids are never reused.",
  "commandOutputsMaxMib.label": "Most saved output",
  "commandOutputsMaxMib.hint": "For the whole workspace; the oldest go first.",
  "commandMaxOutputKib.label": "Kept per output stream",
  "commandMaxOutputKib.hint": "What a run prints past it is dropped, and the saved text says how much.",
  "commandResultLines.label": "Result cut at lines",
  "commandResultLines.hint": "A result longer than this is cut to its head and tail.",
  "commandResultChars.label": "Result cut at characters",
  "commandResultChars.hint": "A result longer than this is cut likewise.",
  "commandHeadLines.label": "Head lines of a cut result",
  "commandHeadLines.hint": "Must stay below the result lines, so a tail is left.",
  "commandReadLines.label": "Lines of one read_output",
  "commandReadLines.hint": "Most lines one read of a saved output returns.",
  "commandTrimLines.label": "Lines of trim_log",
  "commandTrimLines.hint": "Error lines shown when the call gives no maximum.",
  range: "{min} to {max}. Default {default}.",
  reset: "Reset to default",
  resetLabel: "Reset {field} to its default",
  save: "Save",
  saving: "Saving…",
  saved: "Saved.",
  unchanged: "Nothing to save: these are the values in use.",
  failed: "The command settings were not saved: {error}",
  note: "Kept on this computer, in Papote's own database (SQLite), not in the workspace's files in git. A change applies to the next run.",
} as const;

export type CommandSettingsKey = keyof typeof EN;

/** The text of `key`, with `{name}` put in from `values` (numbers in the locale). */
export function cs(key: CommandSettingsKey, values: Record<string, string | number> = {}, locale?: string): string {
  return EN[key].replace(/\{(\w+)\}/g, (whole, name: string) => {
    const value = values[name];
    if (value === undefined) return whole;
    return typeof value === "number" ? value.toLocaleString(locale ?? "en-US") : value;
  });
}

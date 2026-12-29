// Settings › This workspace › Commands' words, as logSettingsStrings.ts: the shell's English
// catalogue for this card, values put in by name, numbers in the locale.

import { catalogue } from "../../state/catalog";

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
  "commandReadLines.label": "Lines per read of a saved output",
  "commandReadLines.hint": "Most lines an agent gets back each time it reads a saved output.",
  "commandTrimLines.label": "Lines of an error summary",
  "commandTrimLines.hint": "Most error lines a summary of a long log shows, unless the agent asks for another number.",
  failed: "The command settings were not saved: {error}",
  applies: "A change applies to the next run.",
} as const;

export type CommandSettingsKey = keyof typeof EN;

/** The text of `key`, with `{name}` put in from `values` (numbers in the locale). */
export const cs = catalogue(EN).t;

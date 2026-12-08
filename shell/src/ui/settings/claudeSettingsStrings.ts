// Settings › This workspace › Claude Code's words, as commandSettingsStrings.ts: the shell's English
// catalogue for this card, values put in by name, numbers in the locale.

import { catalogue } from "../../state/catalog";

const EN = {
  title: "Claude Code",
  intro: "How long Claude Code may take to start or stay silent, how many of its processes run at once, and how much memory one may hold.",
  "claudeStartSeconds.label": "Start timeout",
  "claudeStartSeconds.hint": "A start that sends no first message in this time fails as unavailable.",
  "claudeIdleMinutes.label": "Silence timeout",
  "claudeIdleMinutes.hint": "A running segment that prints nothing for this long, with no Papote call running, is stopped.",
  "claudeMaxProcesses.label": "Processes at once",
  "claudeMaxProcesses.hint": "The next segment waits for a free place.",
  "claudeMaxMemoryMb.label": "Memory per process tree",
  "claudeMaxMemoryMb.hint":
    "The memory the Claude Code process and what it starts may hold, in MB. Past it the tree is killed and the turn fails with the reason.",
  failed: "The Claude Code settings were not saved: {error}",
  applies: "A change applies to the next segment.",
} as const;

export type ClaudeSettingsKey = keyof typeof EN;

/** The text of `key`, with `{name}` put in from `values` (numbers in the locale). */
export const cls = catalogue(EN).t;

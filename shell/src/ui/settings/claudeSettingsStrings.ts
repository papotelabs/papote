// Settings › This workspace › Claude Code's words, as commandSettingsStrings.ts: the shell's English
// catalogue for this card, values put in by name, numbers in the locale.

import { catalogue } from "../../state/catalog";

const EN = {
  title: "Claude Code",
  intro: "How long Claude Code may take to start or stay silent, how many of its processes run at once, and how much memory one may hold.",
  "claudeStartSeconds.label": "Start timeout",
  "claudeStartSeconds.hint": "A start that sends no first message in this time fails as unavailable.",
  "claudeIdleMinutes.label": "Silence timeout",
  "claudeIdleMinutes.hint": "A run of Claude Code that prints nothing for this long, while no Papote tool is working for it, is stopped.",
  "claudeMaxProcesses.label": "Processes at once",
  "claudeMaxProcesses.hint":
    "How many agent processes run at the same time, one per conversation at work. Claude Code, Codex and Gemini are each counted apart. Without a limit, every conversation starts at once; with one, further conversations wait until one stops. Each process can use memory up to {memory}, set below.",
  "claudeMaxMemoryMb.label": "Memory per process tree",
  "claudeMaxMemoryMb.hint":
    "The memory the Claude Code process and what it starts may hold, in MB. Past it the tree is killed and the turn fails with the reason.",
  failed: "The Claude Code settings were not saved: {error}",
  applies: "A change applies to the next run.",
} as const;

export type ClaudeSettingsKey = keyof typeof EN;

/** The text of `key`, with `{name}` put in from `values` (numbers in the locale). */
export const cls = catalogue(EN).t;

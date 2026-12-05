// The words of a conversation's live turn (ui/dock/TurnLines.tsx) and of its opening. The shell has
// no i18n layer yet (wiki: UI component guidelines, "What exists"), so this is their English
// catalogue, the pattern of providerStrings.ts: named placeholders, durations by `Intl`.

import { fill, pluralForm } from "./catalog";
import { formatDuration } from "./outside";

const EN = {
  "opening": "Opening the conversation",
  "opening.count.one": "{count} message",
  "opening.count.other": "{count} messages",
  "thinking": "{agent} is thinking · {elapsed}",
  "thinkingLong": "{agent} is still thinking · {elapsed}",
  "done": "{agent} · Done · {elapsed}",
  "doneTail": "Done · {elapsed}",
  "failed": "The turn stopped on an error.",
  "tool.running": "Running",
  "tool.done": "Done",
  "tool.failed": "Failed",
  "tool.waiting": "Not answered",
  "nested.head": "↳ {agent}, called by {caller}",
  "nested.task": "Task from {caller}",
} as const;

export type TurnStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export function tt(key: TurnStringKey, values: Record<string, string> = {}): string {
  return EN[key].replace(/\{(\w+)\}/g, (whole, name: string) => values[name] ?? whole);
}

/** How many messages a conversation holds, in the plural form the locale's rules pick: "34 messages". */
export function messageCountText(count: number): string {
  return fill(EN[`opening.count.${pluralForm(count)}`], { count });
}

/** A time spent, in whole seconds, in the locale's units: `3 sec`, `1 min 4 sec`. */
export function elapsedText(ms: number, locale?: string): string {
  return formatDuration(Math.max(0, Math.floor(ms / 1000)), locale);
}

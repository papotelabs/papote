// The words of a conversation's live turn (ui/dock/TurnLines.tsx) and of its opening. The shell has
// no i18n layer yet (wiki: UI component guidelines, "What exists"), so this is their English
// catalogue, the pattern of providerStrings.ts: named placeholders, durations by `Intl`.

import { catalogue } from "./catalog";
import { formatDuration } from "./outside";

const EN = {
  "opening": "Opening the conversation",
  "opening.count.one": "{count} message",
  "opening.count.other": "{count} messages",
  "thinking": "{agent} is thinking · {elapsed}",
  "thinkingLong": "{agent} is still thinking · {elapsed}",
  "place": "Waiting for a free place · {elapsed}",
  "place.why": "The workspace's limit on agent processes running at once is reached. This conversation goes on as soon as a place is free.",
  "place.link": "Change the limit in Settings › Workspace › Limits",
  "done": "{agent} · Done · {elapsed}",
  /** A reply saved before its author was recorded, when nothing else proves who wrote it. */
  "author.unknown": "Agent",
  "failed": "The turn stopped on an error.",
  "tool.running": "Running",
  "tool.done": "Done",
  "tool.failed": "Failed",
  "tool.waiting": "Not answered",
  "tool.partial": "Some failed",
  /** A call whose card the person declined: neither done nor failed. */
  "tool.declined": "Declined",
  /** A tool as words (state/format.ts toolWords): its plugin, then the tool. */
  "tool.words": "{plugin} · {tool}",
  /** The owner of the core's own tools (`papote.ask`), in place of a plugin's name. */
  "tool.core": "Papote",
  /** A finished call's disclosure (ui/dock/ToolStep.tsx). */
  "tool.show": "Show the input and result of {tool}",
  "tool.id": "Tool",
  "tool.input": "Input",
  "tool.result": "Result",
  "tool.noInput": "No input",
  "tool.noResult": "No result yet",
  "tool.showAll": "Show all ({count} characters)",
  "tool.showLess": "Show less",
  /** A failed call's reason on its row, cut from the result's first line. */
  "tool.failedWhy": "Failed: {reason}",
  /** `papote.confirm` let through by the approval level, no card shown: `{action}` drawn bold. */
  "tool.wentAhead": "Went ahead (approval level): {action}",
  /** A group's count of the calls whose card was declined. */
  "group.declined": "· {count} declined",
  "group.failed": "· {count} failed",
  "nested.head": "↳ {agent}, called by {caller}",
  "nested.task": "Task from {caller}",
} as const;

export type TurnStringKey = keyof typeof EN;

const words = catalogue(EN);
/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const tt = words.t;
/** The text of `key` cut around its `{slot}`: what goes before and after an element drawn there. */
export const ttAround = words.around;

/** How many messages a conversation holds, in the plural form the locale's rules pick: "34 messages". */
export function messageCountText(count: number): string {
  return words.count("opening.count", count);
}

/** A time spent, in whole seconds, in the locale's units: `3 sec`, `1 min 4 sec`. */
export function elapsedText(ms: number, locale?: string): string {
  return formatDuration(Math.max(0, Math.floor(ms / 1000)), locale);
}

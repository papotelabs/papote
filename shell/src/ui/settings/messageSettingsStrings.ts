// Settings › This workspace › Messages' words, as claudeSettingsStrings.ts: the shell's English
// catalogue for this card, values put in by name, numbers in the locale.

import { catalogue } from "../../state/catalog";

const EN = {
  title: "Messages between conversations",
  intro: "How long an agent waits when it sends a message to another conversation and asks for the answer.",
  "messageWaitMinutes.label": "Wait for another conversation's answer",
  "messageWaitMinutes.hint":
    "An agent that sends a message with papote.send_message and wait waits this long for the answer, unless its call sets its own time.",
  failed: "The message settings were not saved: {error}",
  applies: "A change applies to the next wait.",
} as const;

export type MessageSettingsKey = keyof typeof EN;

/** The text of `key`, with `{name}` put in from `values` (numbers in the locale). */
export const mss = catalogue(EN).t;

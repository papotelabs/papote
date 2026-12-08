// The words of a plugin's permissions as the cards and pages tell them: the `permission-refused`
// card (what was refused, the answer's failures) and the Granted and Blocked lists (where an item
// came from, the line under them), by key, in one place (the shell has no i18n layer yet: wiki,
// UI component guidelines, "What exists"). Plugins' and levels' names are shown as they are.

import { catalogue } from "./catalog";

const EN = {
  // The permission-refused card: each resource's title noun and row label
  "resource.file.noun": "a file",
  "resource.file.label": "Files",
  "resource.program.noun": "a program",
  "resource.program.label": "Runs",
  "resource.network.noun": "a connection",
  "resource.network.label": "Network",
  "resource.secret.noun": "a secret",
  "resource.secret.label": "Secrets",
  "refused.core": "Papote",
  // Why an answer to it failed
  "refused.allowOnceFile": "Allow once is not offered for a file: its grant applies when the plugin next starts. Choose Always allow or Keep refused.",
  "refused.turnEnded": "The turn has ended, so Allow once no longer applies. Choose Always allow or Keep refused.",
  "refused.nothingToReload": "Nothing is waiting for a reload: the plugin already has this grant.",
  "refused.answered": "This card was already answered.",
  "refused.busy": "This card is already being answered. Try again in a moment.",
  // Where a granted item came from
  "origin.requested": "Requested by the plugin",
  "origin.person": "Added by you",
  "origin.level": "Added by {level}",
  "origin.levelInConversation": "Added by {level} in a conversation",
  "origin.papote": "Added by you, or from a card",
  // The line under the lists
  "lists.anythingElse": "Anything else: added or asked by the agent's approval level when a tool needs it; refused otherwise.",
  "lists.papoteAnythingElse": "Anything else the assistant's commands need: added or asked by the agent's approval level when a command needs it; refused otherwise.",
} as const;

export type PermissionKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const pw = catalogue(EN).t;

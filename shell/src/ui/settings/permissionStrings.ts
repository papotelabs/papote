// The words of the permission cards of Settings (a plugin's granted items, the permission lists),
// as the other `*Strings.ts`: the shell's English catalogue for them, values put
// in by name, numbers in the locale, plurals by the locale's rules (state/catalog.ts).

import { catalogue } from "../../state/catalog";

const EN = {
  // A plugin's granted items (PluginGrants.tsx), after a change.
  "grants.unblocked": "Unblocked {item}.",
  "grants.blocked": "Blocked {item}.",
  "grants.doneRestarted": "{done} {restarted}",
  // The Granted and Blocked lists (PermissionLists.tsx)
  "lists.granted": "Granted",
  "lists.blocked": "Blocked",
  "lists.blockedSays": "{says}. Refused at once, with no card.",
  "lists.grantedSays": "{says}. {origin}.",
  "lists.notOnPath": "Not found on PATH when granted: a call naming it fails.",
  "lists.runsFrom": "Runs from {path}",
  "lists.unblock": "Unblock",
  "lists.unblockLabel": "Unblock {item}",
  "lists.block": "Block",
  "lists.blockLabel": "Block {item}",
  "lists.remove": "Remove",
  "lists.removeLabel": "Remove {item}",
} as const;

export type PermissionKey = keyof typeof EN;

const words = catalogue(EN);
/** The text of `key`, with `{name}` put in from `values`. */
export const ps = words.t;
/** The text of `base`'s plural form for `count` (`{count}` is put in too). */
export const psCount = words.count;
/** The text of `key` cut around `{slot}`, for an element drawn there. */
export const psAround = words.around;

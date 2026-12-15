// The words of a link that leaves Papote (state/external.ts). English catalogue in the pattern of
// showLinkStrings.ts (the shell has no i18n layer yet).

import { catalogue } from "./catalog";

const EN = {
  /** After the address in the tooltip of an `http:` link (wiki: Automated notes, "Links in a note"). */
  "notEncrypted": "not encrypted",
} as const;

export type ExternalStringKey = keyof typeof EN;

/** The text of `key`. */
export const xt = catalogue(EN).t;

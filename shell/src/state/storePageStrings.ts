// The words of a plugin's store page that state/storePage.ts writes (the sentence under a
// requirement), by key, in one place (the shell has no i18n layer yet: wiki, UI component
// guidelines, "What exists").

import { catalogue } from "./catalog";

const EN = {
  "req.found": "{name} {version}",
  "req.addedFits": "{found} is added to {workspace}, which fits.",
  "req.added": "{name} is added to {workspace}.",
  "req.wouldAdd": "{found} is found but not added to {workspace}: adding this plugin adds it too.",
  "req.mismatch": "{found} is found, but this plugin needs {range}.",
  "req.missing": "{name} is not found in this Papote, so this plugin cannot be added.",
} as const;

/** The store page's catalogue: `storePageWords.t(key, values)`. */
export const storePageWords = catalogue(EN);

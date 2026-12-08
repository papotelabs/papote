// The words said of file roots a plugin cannot start with on this machine (state/unusable.ts), by
// key, in one place (the shell has no i18n layer yet: wiki, UI component guidelines, "What exists").

import { catalogue } from "./catalog";

const EN = {
  // Beside a root, by the core's reason
  "note.os": "Can't be used on {os}",
  "note.appData": "Refused: it would reach Papote's own data",
  "note.noHome": "Can't be used: this machine has no home folder",
  "note.noFolder": "Set this workspace's folder first: the plugin can't start without it",
  // After a root in a listed plugin's line
  "clause.os": "can't be used on {os}",
  "clause.appData": "would reach Papote's own data",
  "clause.noHome": "needs a home folder this machine doesn't have",
  "clause.noFolder": "needs this workspace's folder",
  "thisSystem": "this system",
  // A listed plugin's line (Settings › Marketplace)
  "root": "{root}, which {clause}",
  "rootSeparator": "; ",
  "line.added": "Won't start: it asks for {roots}.",
  "line.listed": "Would not start here: it asks for {roots}.",
  "folder.added": "Won't start: it uses this workspace's folder, which is not set.",
  "folder.listed": "Would not start here: it uses this workspace's folder, which is not set.",
} as const;

/** The unusable roots' catalogue: `unusableWords.t(key, values)`. */
export const unusableWords = catalogue(EN);

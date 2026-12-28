// The words of the Ctrl K palette's own groups (the workspaces and conversations found by name)
// and of its failures (a result that cannot be run), by key, in one place
// (the shell has no i18n layer yet: wiki, UI component guidelines, "What exists"). Plugins' names,
// results' titles and commands' ids are shown as they are.

import { catalogue } from "./catalog";

const EN = {
  "group.workspaces": "Workspaces",
  "group.conversations": "Conversations",
  "run.cannotOpen": "Papote could not open “{title}”.",
  "run.badLink": "{plugin} answered a link Papote cannot open.",
  "run.badRoute": "{plugin} gave an address Papote cannot open.",
  "run.noCommand": "{plugin} has no command “{command}”.",
} as const;

export type PaletteKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const ps = catalogue(EN).t;

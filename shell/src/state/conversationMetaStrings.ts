// The words of a conversation's pills (the items plugins attach: ui/dock/MetaPills.tsx) and their
// right-click menu, by key, in one place (the shell has no i18n layer yet).

import { catalogue } from "./catalog";

const EN = {
  "pill.name": "{label}, {kind}",
  "pill.nameState": "{label}, {kind}, {state}",
  "pill.tip": "{label} · {state}",
  "pill.more": "+{count}",
  "pill.moreTip": "{count} more: {labels}",
  "pill.group": "Attached items",
  "menu.open": "Open in browser",
  "menu.copy": "Copy link",
  "menu.unavailable": "{plugin} does not offer this now",
} as const;

const strings = catalogue(EN);

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const cmt = strings.t;

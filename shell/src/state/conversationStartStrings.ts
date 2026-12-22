// The words of the go-ahead card a plugin view's `conversation.start` raises
// (ui/cards/StartConversationsDialog.tsx), by key, in one place (the shell has no i18n layer yet).
// The plugin's name, the agents, the titles and the tasks come from outside and are shown as they are.

import { catalogue } from "./catalog";

const EN = {
  "title.one": "{plugin} wants to start {count} conversation",
  "title.other": "{plugin} wants to start {count} conversations",
  "signed": "Asked by the plugin {plugin}. Nothing starts until you press Start.",
  "agent": "Agent",
  "task": "Task",
  "showAll": "Show the whole task",
  "showLess": "Show less",
  "note": "Each conversation works in a folder of its own, and nothing is merged without your review.",
  "start.one": "Start {count} conversation",
  "start.other": "Start {count} conversations",
  "starting": "Starting…",
  "cancel": "Cancel",
  "busy": "A start card of this view is already waiting for an answer.",
} as const;

const words = catalogue(EN);
/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const scs = words.t;
/** The text of `base`'s plural form for `count` (`title` → `title.one` / `title.other`), `{count}` filled too. */
export const scsCount = words.count;

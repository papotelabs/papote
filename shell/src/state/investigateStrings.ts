// The words of the Investigate button and of the first message it sends, in one place (the shell
// has no i18n layer yet: wiki, UI component guidelines, "What exists"). The message is read by an
// agent, so it stays in the catalogue's language, English.

import { catalogue } from "./catalog";

const EN = {
  "button": "Investigate",
  "button.busy": "Starting…",
  "button.title": "Start a conversation that investigates this error",
  "button.failed": "Could not start it: {message}",
  "msg.intro": "An error showed in Papote's interface. Investigate it: find its cause from the context below, without asking me first, and say what you found and what fixes it.",
  "msg.error": "Error",
  "msg.context": "Context",
  "msg.surface": "Where it showed",
  "msg.conversation": "Conversation",
  "msg.conversationTitled": "{id} ({title})",
  "msg.plugin": "Plugin",
  "msg.tool": "Tool",
  "msg.code": "Code",
  "msg.at": "When",
  "msg.args": "Arguments of {tool}",
  "msg.details": "Details",
  "msg.cut": "… ({count} more characters cut)",
  "surface.toast": "a toast",
  "surface.bell": "a bell entry",
  "surface.turn-failed": "the turn failed card",
  "surface.working-folder-failed": "the working folder failed card",
  "surface.permission-refused": "the permission refused card",
  "surface.notification": "a notification card",
  "surface.tool-call": "a failed tool call line in the conversation",
  "surface.command": "a failed command line in the conversation",
  "surface.view-failed": "a plugin view that failed",
  "surface.cant-start": "a plugin's file roots note (it cannot start)",
  "surface.settings": "a settings page",
  "surface.install": "a plugin install or marketplace page",
  "surface.workspace": "a workspace view or dialog",
  "surface.conversation-panel": "a conversation's panel, menu or dialog",
  "surface.editor": "the file editor or diff view",
  "surface.terminal": "a terminal",
  "surface.card": "a card in a conversation",
  "surface.explain": "the Explain block of a card or tool call in a conversation (the explanation could not be made)",
} as const;

export type InvestigateKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const ivs = catalogue(EN).t;

// The words of the Explain button and block, and of the text it sends to explain a card, in one
// place (the shell has no i18n layer yet). The card text is read by a model, so it stays English.

import { catalogue } from "./catalog";

const EN = {
  "button": "Explain",
  "button.hide": "Hide explanation",
  "button.title": "Explain this in plain words",
  "block.label": "Explanation",
  "block.loading": "Explaining…",
  "block.failed": "Could not explain it: {message}",
  "block.retry": "Retry",
  "block.hide": "Hide",
  "msg.card": "Card",
  "msg.toolCall": "Tool call",
  "msg.kind": "Kind",
  "msg.owner": "Owner",
  "msg.status": "Status",
  "msg.outcome": "Answer given",
  "msg.question": "Question",
  "msg.multi": "several choices allowed",
  "msg.single": "one choice",
  "msg.option": "Option",
  "msg.action": "Action",
  "msg.details": "Details",
  "msg.why": "Why it asks",
  "msg.tool": "Held tool",
  "msg.host": "Host",
  "msg.plugin": "Plugin",
  "msg.target": "Target",
  "msg.warnings": "Warnings",
  "msg.choices": "Choices",
  "msg.firstUse": "First use of this tool in the workspace",
  "msg.typed": "The person must type a phrase to confirm",
  "msg.fallback": "Text",
  "msg.data": "Data",
  "msg.name": "Tool",
  "msg.args": "Arguments",
  "msg.result": "Result",
  "msg.failed": "The call failed.",
  "msg.ok": "The call succeeded.",
  "msg.noResult": "The call has no result yet.",
  "msg.cut": "… ({count} more characters cut)",
} as const;

export type ExplainKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const exs = catalogue(EN).t;

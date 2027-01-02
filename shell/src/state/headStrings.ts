// The words of the open conversation's header (ui/dock/ConversationView.tsx's Head, StatusLine.tsx,
// UsageMeter.tsx and UsageDetails.tsx; mockups: conversation/header-redo): the usage meter's
// reading and name, and the Details popover it opens. English catalogue in the pattern of
// conversationStrings.ts.

import { catalogue } from "./catalog";

const EN = {
  /** The status line, the header's second row. */
  "row.label": "Status",
  /** After the percent on the meter, where the row has room. */
  "meter.context": "context",
  /** The context's size while no provider has reported the model's window. */
  "meter.tokens": "{tokens} tokens",
  /** The meter's accessible name and tooltip: what it says whole, then what a press does. */
  "meter.name": "{usage}. Show the details",
  "meter.cost": "Cost {cost}",
  "meter.costEstimate": "Cost {cost}, an estimate",
  "meter.share": "context {share} full",
  "meter.tokensUsed": "context {tokens} tokens",
  "meter.both": "{cost}, {context}",
  /** The Details popover. */
  "details.label": "Details",
  "details.usage": "Usage",
  "details.cost": "Cost",
  "details.context": "Context",
  "details.model": "Model",
  "details.tags": "Tags",
  "details.plugins": "From plugins",
  "details.share": "{share} · {tokens} of {window} tokens",
  "details.tokens": "{tokens} tokens",
  "details.contextBar": "Context used",
  "details.after": "after the latest model call",
  "details.noContext": "Nothing yet: no model call has reported it.",
  "details.compact": "Compact",
  "details.compacting": "Compacting…",
  "details.noTags": "No tags",
  "details.editTags": "Edit tags…",
} as const;

export type HeadStringKey = keyof typeof EN;

const words = catalogue(EN);
/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const hdt = words.t;

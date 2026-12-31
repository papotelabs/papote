// Words of the core cards that have no catalogue of their own yet, in one place (the shell has no
// i18n layer yet: wiki, UI component guidelines, "What exists"): the `working-folder-failed` card
// (wiki: Core tools and cards › working-folder-failed, core-cards.html's #k-working-folder-failed),
// a question option's preview and the budget card's settled line.

import type { Card } from "@bindings/Card";
import { catalogue } from "../../state/catalog";

const EN = {
  "wf.title": "Couldn't make this conversation's working folder",
  "wf.titleGone": "This conversation's working folder is gone",
  "wf.from": "From {plugin}",
  "wf.notStarted": "The turn hasn't started. Nothing was written to the workspace folder.",
  "wf.gone": "Retry makes a new folder. Nothing was written to the workspace folder.",
  "wf.retry": "Retry",
  "wf.retryTitle": "Asks {plugin} to make the folder again",
  "wf.workspace": "Work in the workspace folder",
  "wf.workspaceTitle": "This conversation only: it works in the workspace's own folder",
  "wf.settled.retried": "✓ You tried again to make the working folder",
  "wf.settled.workspace": "✓ You chose the workspace folder",
  "wf.settled.expired": "■ The turn was stopped before the working folder was made",
  "question.recommended": "Recommended",
  "question.other": "Other",
  "question.notes": "Additional notes or question",
  "question.notesOn": "Additional notes or question on: {header}",
  /** An option's preview, focusable so the keys scroll it: its accessible name. */
  "question.preview": "Preview of {option}",
  "budget.continued": "✓ You continued once: another {round} for this turn",
  "budget.unmeasured": "Turn paused: the plan's usage was not reported, so the cap could not be checked",
  "budget.stopped": "■ You stopped the turn at its cap",
  "add.reason": "Why {agent} proposes it:",
  "add.reaches": "its tools reach {agent} from its next step",
  "refused.failed": "The call has already failed; {agent} goes on and is told your answer at its next step.",
  "turnFailed.interrupted": "Papote restarted while this turn was running, so its last step was cut off. A tool that was running may have partly run; {agent} is told so if you resume.",
  // What each card is, in its head's badge (by the core's kind); a kind this shell does not know says "Card".
  "badge.question": "Question",
  "badge.confirmation": "Permission",
  "badge.notification": "Notification",
  "badge.secret": "Secret",
  "badge.file": "File",
  "badge.turn-failed": "Turn stopped",
  "badge.working-folder-failed": "Working folder",
  "badge.budget-paused": "Budget",
  "badge.add-plugin": "New plugin",
  "badge.link-mcp": "MCP server",
  "badge.permission-refused": "Permission",
  "badge.lessons": "Lessons",
  "badge.agent-call": "Agent",
  "badge.other": "Card",
  /** A plugin's card whose plugin this window cannot name (outside any workspace). */
  "badge.plugin": "Plugin",
  /** A plugin's card: its accessible name. */
  "plugin.label": "Card from {plugin}",
} as const;

export type CardWordKey = keyof typeof EN;

export const cw = catalogue(EN).t;

function isBadgeKey(key: string): key is CardWordKey {
  return key.startsWith("badge.") && Object.hasOwn(EN, key);
}

/** What a core card of `kind` is, in words, for its badge: never the kind's id. */
export function cardBadge(kind: string): string {
  const key = `badge.${kind}`;
  return isBadgeKey(key) ? cw(key) : cw("badge.other");
}

type WorkingFolderRecord = Extract<Card, { kind: "working-folder-failed" }>;

/** What a settled card says, or null while it is pending; an outcome this shell cannot read shows the card's fallback. */
export function workingFolderSettled(card: WorkingFolderRecord): { tone: "ok" | "no"; text: string } | null {
  if (card.status === "pending") return null;
  if (card.status === "expired") return { tone: "no", text: cw("wf.settled.expired") };
  const o = card.outcome;
  const choice: unknown = o !== null && "choice" in o ? o.choice : null;
  if (choice === "retried") return { tone: "ok", text: cw("wf.settled.retried") };
  if (choice === "workspace-folder") return { tone: "ok", text: cw("wf.settled.workspace") };
  return { tone: "no", text: card.fallback };
}

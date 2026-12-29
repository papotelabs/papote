// The words of the turn-failed card, and what each settled outcome says, in one place (the shell
// has no i18n layer yet: wiki, UI component guidelines, "What exists").

import type { Card } from "@bindings/Card";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import { catalogue } from "./catalog";
import { modelLabel } from "./pame";

type TurnFailedRecord = Extract<Card, { kind: "turn-failed" }>;

const EN = {
  "stopped": "■ You stopped the turn",
  "switched": "✓ You switched to {model} · the turn went on",
  "resumed": "✓ You resumed · the turn went on from its last saved step",
  "retried": "✓ You tried again · the turn went on",
  "expired": "■ This card expired",
  "retry": "Try again",
  "switch": "Switch model",
  "switch.label": "Model to switch to",
  "switch.loading": "Loading the models…",
  "switch.none": "No model is offered.",
  "providers.link": "Settings › Agents & models › Providers",
  "tiers.link": "Settings › Agents & models › Model tiers",
  "providers.hint": "Map a model to the tier there, or switch to another model here.",
  "providers.authHint": "Sign in again or change the key in the provider's settings:",
  /** The card's title, by why the turn stopped. */
  "title.provider-unavailable": "The provider is unavailable",
  "title.rate-limit": "Rate limit reached",
  "title.context-full": "The conversation is too long for the model",
  "title.authentication": "The provider refused the sign-in",
  "title.compaction-failed": "Compacting failed",
  "title.interrupted": "Papote restarted during the turn",
  "title.no-tier-mapped": "No model for this tier",
  "title.other": "The model call failed",
  /** Context full: stop the turn, then compact the conversation (the core compacts only on the person's turn). */
  "compact": "Stop and compact",
  "compact.title": "Stops this turn, then shrinks the conversation to a summary the model reads from the next message",
  "compact.hint": "Compacting ends this turn first: send your message again once the conversation is compacted.",
} as const;

export type TurnFailedKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const tfs = catalogue(EN).t;

export interface SettledLine {
  tone: "ok" | "no";
  text: string;
}

/** What a settled card says; `stopped` first, then `switched`, `resumed`, `retried`; any other expiry says it expired. */
export function settledLine(card: TurnFailedRecord, options: ChoiceOptions | null): SettledLine | null {
  if (card.status === "pending") return null;
  const o = card.outcome;
  const choice = o !== null && "choice" in o ? o.choice : null;
  if (choice === "stopped") return { tone: "no", text: tfs("stopped") };
  if (choice === "switched") {
    const model = o !== null && "model" in o && o.model !== undefined ? o.model : "";
    return { tone: "ok", text: tfs("switched", { model: modelLabel(options, card.data.provider, model) }) };
  }
  if (choice === "resumed") return { tone: "ok", text: tfs("resumed") };
  if (choice === "retried") return { tone: "ok", text: tfs("retried") };
  return { tone: "no", text: tfs("expired") };
}

/** The card's title for why the turn stopped; a reason this shell does not know reads as `other`'s. */
export function turnFailedTitle(reason: string): string {
  const key = `title.${reason}`;
  return isKey(key) ? tfs(key) : tfs("title.other");
}

function isKey(key: string): key is TurnFailedKey {
  return Object.hasOwn(EN, key);
}

/** Which buttons a pending card offers for its reason. */
export function offered(reason: TurnFailedRecord["data"]["reason"]): { resume: boolean; retry: boolean; switchModel: boolean; compact: boolean } {
  return {
    resume: reason === "interrupted",
    // Try again would meet the same missing tier: the core refuses it for `no-tier-mapped`.
    retry: reason !== "interrupted" && reason !== "context-full" && reason !== "no-tier-mapped",
    switchModel: reason !== "interrupted",
    compact: reason === "context-full",
  };
}

/** One entry of the model picker: a provider's model. */
export interface ModelPick {
  value: string;
  provider: string;
  model: string;
  label: string;
  detail: string;
}

const SEP = "\t";

/** Every model of every configured provider, as the agent chip's panel lists them. */
export function modelPicks(options: ChoiceOptions | null): ModelPick[] {
  return (options?.providers ?? []).flatMap((p) =>
    p.models.map((m) => ({ value: `${p.id}${SEP}${m.id}`, provider: p.id, model: m.id, label: m.label, detail: p.label })),
  );
}

export function parsePick(value: string): { provider: string; model: string } | null {
  const i = value.indexOf(SEP);
  return i < 0 ? null : { provider: value.slice(0, i), model: value.slice(i + 1) };
}

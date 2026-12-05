// Which conversations can be learned from (wiki: Learning from conversations, 1. What the person
// does): once their turn has ended, in a workspace, a selection of one workspace and at most ten.
// No DOM and no connection here, so the menus' offers and their tests read it alone.

import type { Conversation } from "@bindings/Conversation";

/** Most conversations one run reads (the core's `MAX_SELECTED`). */
export const MAX_LEARN = 10;

/** What the checks read of a conversation. */
export type LearnRow = Pick<Conversation, "id" | "title" | "workspace" | "state"> & Partial<Pick<Conversation, "messageCount">>;

/** Why a conversation cannot be learned from now, `null` when it can: once its turn has ended. */
export function learnWhy(c: Pick<LearnRow, "workspace" | "state" | "messageCount">): string | null {
  if (c.workspace === null) return "in a workspace only";
  if (c.state === "working") return "once its turn ends";
  if (c.state === "needs-you") return "answer it first";
  if (c.messageCount === 0) return "nothing to learn from yet";
  return null;
}

/** The selection's rows that can be learned from, all of one workspace and at most `MAX_LEARN`; else why none. */
export function learnable(rows: readonly LearnRow[]): { rows: LearnRow[]; why: string | null } {
  const fit = rows.filter((r) => learnWhy(r) === null);
  if (fit.length === 0) return { rows: [], why: learnWhy(rows[0] ?? { workspace: null, state: "your-turn" }) };
  const ws = fit[0]?.workspace ?? null;
  if (fit.some((r) => r.workspace !== ws)) return { rows: [], why: "from one workspace at a time" };
  if (fit.length > MAX_LEARN) return { rows: [], why: `at most ${String(MAX_LEARN)} at a time` };
  return { rows: fit, why: null };
}

/** "about 48k tokens · ≈ $0.70", or the tokens alone when the model's price is unknown. */
export function estimateText(e: { tokens: number; costUsd: number | null }): string {
  const tokens = e.tokens >= 1000 ? `${String(Math.round(e.tokens / 1000))}k` : String(e.tokens);
  const cost = e.costUsd === null ? "" : ` · ≈ $${Math.max(0.01, e.costUsd).toFixed(2)}`;
  return `about ${tokens} tokens${cost}`;
}

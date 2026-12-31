// A subscription's cost as the share it used of the plan's 5-hour window, never dollars (wiki:
// Claude Code provider). A turn on a plan carries `planMicros` (5 % is 5_000_000); a conversation's
// plan share is its outside session's. The dollars a conversation spent are what is left of its
// `costMicros` once the plan turns' estimate (`planCostMicros`) is taken off: the two units are
// shown side by side and never added. Pure.

import type { CapUnit } from "@bindings/CapUnit";
import type { OutsideSession } from "@bindings/OutsideSession";
import type { Turn } from "@bindings/Turn";
import { formatCost } from "./format";

/** What a cost cap counts in, where the provider is not known: both. */
export type CapUnitOrBoth = CapUnit | "both";

/** The share of the 5-hour window, as the person reads it: `5 %`, `0.4 %`, `<0.1 %`, `12 %`. */
export function formatPlanPercent(micros: number): string {
  const points = Math.max(0, micros) / 1_000_000;
  if (points > 0 && points < 0.1) return "<0.1 %";
  const text = points < 10 ? String(Math.round(points * 10) / 10) : String(Math.round(points));
  return `${text} %`;
}

/** A turn's cost: its share of the plan's window when it ran on a plan, else its dollars. */
export function turnCostText(turn: Pick<Turn, "costMicros" | "planMicros">): string {
  return turn.planMicros === undefined ? formatCost(turn.costMicros) : formatPlanPercent(turn.planMicros);
}

/** What a conversation's header holds of a cost. */
export interface CostOf {
  costMicros: number;
  outsideSession?: OutsideSession;
}

/** Whether the conversation has turns on a plan: its session counts a share, or has read the 5-hour window. */
export function onPlan(conversation: Pick<CostOf, "outsideSession">): boolean {
  const session = conversation.outsideSession;
  if (session === undefined) return false;
  return session.planMicros > 0 || session.planCostMicros > 0 || session.plan?.fiveHour != null;
}

/**
 * A conversation's cost: the dollars it spent, and the share of the plan's window its plan turns
 * used. `$0.12`, `5 %`, or `5 % · $0.12` when both; `$0.00` when it spent nothing.
 */
export function conversationCostText(conversation: CostOf): string {
  const session = conversation.outsideSession;
  const planCost = session?.planCostMicros ?? 0;
  const plan = session?.planMicros ?? 0;
  if (plan <= 0 && planCost <= 0) return formatCost(conversation.costMicros);
  const dollars = Math.max(0, conversation.costMicros - planCost);
  const share = formatPlanPercent(plan);
  return dollars > 0 ? `${share} · ${formatCost(dollars)}` : share;
}

/**
 * The unit the open conversation's cap counts in: the plan's when it has turns on one, dollars on
 * a pay-per-token provider (`payPerToken`), else not known: both.
 */
export function capUnitOf(conversation: Pick<CostOf, "outsideSession"> | undefined, payPerToken: boolean): CapUnitOrBoth {
  if (conversation === undefined) return "both";
  if (onPlan(conversation)) return "plan-percent";
  return payPerToken ? "usd" : "both";
}

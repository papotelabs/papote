// What a conversation has used, as its header's usage meter and Details say it (ui/dock/UsageMeter.tsx,
// UsageDetails.tsx): the context's share of the model's window and its tone, and the meter's name.

import type { Conversation } from "@bindings/Conversation";
import { formatCost, formatTokens } from "./format";
import { hdt } from "./headStrings";

/** The meter's tone: warning from 80% of the window, danger from 95%. */
export type UsageTone = "neutral" | "warning" | "danger";
export const WARN_FROM = 80;
export const DANGER_FROM = 95;

/** How full the context is after the latest model call. */
export interface ContextUse {
  tokens: number;
  /** The model's window; null while no provider has reported it. */
  window: number | null;
  /** The share in percent, null without a window. */
  percent: number | null;
}

/** Null before the first model call has reported a size. */
export function contextUse(c: Pick<Conversation, "contextTokens" | "contextWindow">): ContextUse | null {
  const tokens = c.contextTokens;
  if (tokens === undefined || tokens <= 0) return null;
  const window = c.contextWindow !== undefined && c.contextWindow > 0 ? c.contextWindow : null;
  return { tokens, window, percent: window === null ? null : (tokens / window) * 100 };
}

/** "<1%", "8%", "100%": whole percents, never 0% for a context that holds something. */
export function formatShare(percent: number): string {
  return percent < 1 ? "<1%" : `${String(Math.round(percent))}%`;
}

export function usageTone(percent: number | null): UsageTone {
  if (percent === null) return "neutral";
  if (percent >= DANGER_FROM) return "danger";
  return percent >= WARN_FROM ? "warning" : "neutral";
}

/** The meter's name, whole whatever the row shows: "Cost $4.50, an estimate, context 34% full. Show the details". */
export function meterName(costMicros: number, estimated: boolean, use: ContextUse | null): string {
  const cost = hdt(estimated ? "meter.costEstimate" : "meter.cost", { cost: formatCost(costMicros) });
  if (use === null) return hdt("meter.name", { usage: cost });
  const context = use.percent === null
    ? hdt("meter.tokensUsed", { tokens: formatTokens(use.tokens) })
    : hdt("meter.share", { share: formatShare(use.percent) });
  return hdt("meter.name", { usage: hdt("meter.both", { cost, context }) });
}

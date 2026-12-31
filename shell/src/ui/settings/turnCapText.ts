// The per-turn cap's saved values as words, shared by Settings › Workspace › Limits (TurnCap.tsx)
// and the status bar (frame/StatusBar.tsx), so both say the same: 0 is no cap, never "0 steps".
// The cost cap is one number in the unit of the conversation's provider: dollars on a pay-per-token
// one, percent of the plan's 5-hour window on a subscription. Where no provider is known (the
// workspace's settings) it is written in both.

import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";
import { formatCost } from "../../state/format";
import { formatPlanPercent, type CapUnitOrBoth } from "../../state/planCost";
import { capIsSet } from "../../state/settingsForm";
import { tw, twCount } from "./thisWorkspaceStrings";

type Caps = Pick<WorkspaceSettings, "maxStepsPerTurn" | "maxCostPerTurn">;

/** `40 steps`, or `no step limit` for 0. */
export function capStepsText(steps: number): string {
  return capIsSet(steps) ? twCount("cap.stepsCount", steps) : tw("cap.noSteps");
}

/**
 * `$5.00` in dollars, `5 %` of the plan's window, `$5.00 or 5 % of the plan` in `both`; `no cost
 * limit` for 0.
 */
export function capCostText(value: number, unit: CapUnitOrBoth = "both"): string {
  if (!capIsSet(value)) return tw("cap.noCost");
  const usd = formatCost(value * 1_000_000);
  if (unit === "usd") return usd;
  const plan = formatPlanPercent(value * 1_000_000);
  return unit === "plan-percent" ? plan : tw("cap.both", { usd, plan });
}

/** The status bar's line: `Per-turn cap: 40 steps · $5.00`, or `Per-turn cap: unlimited` when neither caps. */
export function capStatusText(caps: Caps, unit: CapUnitOrBoth = "both"): string {
  if (!capIsSet(caps.maxStepsPerTurn) && !capIsSet(caps.maxCostPerTurn)) return tw("cap.statusNone");
  return tw("cap.status", { steps: capStepsText(caps.maxStepsPerTurn), cost: capCostText(caps.maxCostPerTurn, unit) });
}

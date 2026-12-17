// The per-turn cap's saved values as words, shared by Settings › Workspace › Limits (TurnCap.tsx)
// and the status bar (frame/StatusBar.tsx), so both say the same: 0 is no cap, never "0 steps".

import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";
import { formatCost } from "../../state/format";
import { capIsSet } from "../../state/settingsForm";
import { tw, twCount } from "./thisWorkspaceStrings";

type Caps = Pick<WorkspaceSettings, "maxStepsPerTurn" | "maxCostPerTurn">;

/** `40 steps`, or `no step limit` for 0. */
export function capStepsText(steps: number): string {
  return capIsSet(steps) ? twCount("cap.stepsCount", steps) : tw("cap.noSteps");
}

/** `$5.00`, or `no cost limit` for 0. */
export function capCostText(usd: number): string {
  return capIsSet(usd) ? formatCost(usd * 1_000_000) : tw("cap.noCost");
}

/** The status bar's line: `Per-turn cap: 40 steps · $5.00`, or `Per-turn cap: unlimited` when neither caps. */
export function capStatusText(caps: Caps): string {
  if (!capIsSet(caps.maxStepsPerTurn) && !capIsSet(caps.maxCostPerTurn)) return tw("cap.statusNone");
  return tw("cap.status", { steps: capStepsText(caps.maxStepsPerTurn), cost: capCostText(caps.maxCostPerTurn) });
}

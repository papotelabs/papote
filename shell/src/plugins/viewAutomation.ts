// A view's acts on its plugin's automations (packages/plugin/src/automation.ts; wiki: Automated
// notes, "On which computer it runs"): approve one on this computer, approve and run it once, turn
// it off here. Approving is the person's press, so each is honoured only within the press that
// reached the view (viewActs.ts), one act per press, and the shell sends the server's method itself
// (`automation.approve`, `.runNow`, `.revoke`) with the view's own workspace and plugin
// (state/viewAsks.ts `viewAutomationDeps`), never names the view gave: neither the plugin's backend
// nor an agent can approve. Read from what the worker posted, every field checked again.

import type { AutomationApproveResult } from "@bindings/AutomationApproveResult";
import type { AutomationRunNowResult } from "@bindings/AutomationRunNowResult";
import { AUTOMATION_ACTS, automationProblem, type AutomationAct } from "@papote/plugin";
import { conflictReason } from "../api/errorData";
import { VIEW_ACT_WORDS, ViewActRefusal, type ViewActs } from "./viewActs";

/** The server's three methods, bound to one view's workspace and plugin. */
export interface ViewAutomationDeps {
  /** `automation.approve`. */
  approve: (key: string, hash: string) => Promise<AutomationApproveResult>;
  /** `automation.runNow`. */
  runNow: (key: string, hash: string) => Promise<AutomationRunNowResult>;
  /** `automation.revoke`. */
  revoke: (key: string) => Promise<void>;
}

/** A worker's `automation` once read; `problem` is why it is refused when it did not read. */
export interface ReadAutomation {
  t: "automation";
  id: number;
  act: AutomationAct;
  key: string;
  /** The hash the panel showed; empty for a revoke. */
  hash: string;
  problem: string | null;
}

/** Why an act outside the person's press is refused. */
export const AUTOMATION_NO_GESTURE = "Papote approves, runs or turns off an automation for a view only right after the person's own press in it, one per press.";

/** Reads an `automation`; null for another message or one without an id to answer. A malformed one with an id is read as refused. */
export function parseAutomation(data: Record<string, unknown>): ReadAutomation | null {
  if (data.t !== "automation" || typeof data.id !== "number" || !Number.isInteger(data.id)) return null;
  const { act, key, hash } = data;
  const problem = automationProblem(act, key, hash);
  return {
    t: "automation",
    id: data.id,
    act: AUTOMATION_ACTS.find((a) => a === act) ?? "approve",
    key: typeof key === "string" ? key : "",
    hash: typeof hash === "string" ? hash : "",
    problem,
  };
}

/**
 * Answers a read `automation`: `{ state }` once approved, `{ state, started }` for a run, null
 * once turned off; else a {@link ViewActRefusal} (`invalid`, `no-workspace`, `no-gesture`,
 * `changed-since-shown` for a hash that is no longer the automation's) or the server's failure.
 * Checked at once, before any wait: the press is taken only by an act that is sent.
 */
export async function answerAutomation(message: ReadAutomation, deps: ViewAutomationDeps | null, acts: ViewActs): Promise<unknown> {
  if (message.problem !== null) throw new ViewActRefusal("invalid", message.problem);
  if (deps === null) throw new ViewActRefusal("no-workspace", VIEW_ACT_WORDS["no-workspace"]);
  if (!acts.takeAutomation()) throw new ViewActRefusal("no-gesture", AUTOMATION_NO_GESTURE);
  const { act, key, hash } = message;
  try {
    if (act === "revoke") {
      await deps.revoke(key);
      return null;
    }
    if (act === "run") {
      const { state, started } = await deps.runNow(key, hash);
      return { state, started };
    }
    return { state: (await deps.approve(key, hash)).state };
  } catch (error) {
    if (conflictReason(error) === "changed-since-shown") throw new ViewActRefusal("changed-since-shown", VIEW_ACT_WORDS["changed-since-shown"]);
    throw error;
  }
}

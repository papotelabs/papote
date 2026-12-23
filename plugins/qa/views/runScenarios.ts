// What a press on Run or Run all does: `createRun` for each scenario, ONE `startConversations` call
// (the shell shows its own go-ahead card; each conversation gets its own worktree), then
// `attachConversation` for each run whose conversation started and `dropRun` for each that did not
// (a Cancel, an error, a partial start). A Cancel says nothing. The toasts are fixRun.ts's.

import { call, fail, reason, toast, type StartConversation } from "@papote/plugin/view";
import { RUN_ALL_MAX, type CreatedRun } from "../shared/types.ts";
import { TOAST } from "./failures.ts";
import { attempt } from "./fixRun.ts";
import { readCreatedRun } from "./model.ts";
import type { Strings } from "./strings.ts";

/** The agent that plays a scenario. */
export const TESTER = "qa.tester";

/** What a run is started for: a scenario's id and its name, for the toasts. */
export interface Target {
  id: string;
  name: string;
}

let busy = false;

/** Whether a start is under way (its card is open or its answers are being kept). */
export const runBusy = (): boolean => busy;

interface Prepared {
  target: Target;
  created: CreatedRun;
}

/** Creates a pending run for each of `targets`; a failure is told in a toast and leaves that scenario out. */
async function prepare(s: Strings, targets: readonly Target[]): Promise<Prepared[]> {
  const out: Prepared[] = [];
  for (const target of targets) {
    try {
      const created = readCreatedRun(await call("createRun", { scenario: target.id }));
      if (created === null) throw new Error(s.t("unreadable"));
      out.push({ target, created });
    } catch (error) {
      fail(s.t("runCreateFailed", { name: target.name, reason: reason(error) }), { id: TOAST.run });
    }
  }
  return out;
}

/** Drops the pending run of each of `prepared`, telling what could not be dropped. */
async function drop(s: Strings, prepared: readonly Prepared[]): Promise<void> {
  for (const { target, created } of prepared) {
    try {
      await call("dropRun", { runId: created.runId });
    } catch (error) {
      fail(s.t("runKeepFailed", { name: target.name, reason: reason(error) }), { id: TOAST.run });
    }
  }
}

/**
 * Starts a QA run for each of `targets` (the first {@link RUN_ALL_MAX}; the toast says when more
 * remain). Answers the number of conversations that started.
 */
export async function runScenarios(s: Strings, targets: readonly Target[]): Promise<number> {
  if (busy || targets.length === 0) return 0;
  busy = true;
  try {
    const chosen = targets.slice(0, RUN_ALL_MAX);
    const prepared = await prepare(s, chosen);
    if (prepared.length === 0) return 0;
    const entries: StartConversation[] = prepared.map(({ created }) => ({ agent: TESTER, task: created.task, title: created.title }));
    const done = await attempt(entries);
    const started = "cancelled" in done ? [] : done.started;
    let failures = 0;
    for (const [i, one] of prepared.entries()) {
      const conversation = started[i];
      if (!conversation) continue;
      try {
        await call("attachConversation", { runId: one.created.runId, conversation: { id: conversation.id, title: conversation.title } });
      } catch (error) {
        failures += 1;
        fail(s.t("runKeepFailed", { name: one.target.name, reason: reason(error) }), { id: TOAST.run });
      }
    }
    await drop(s, prepared.slice(started.length));
    if ("cancelled" in done) return 0;
    if ("error" in done) {
      fail(s.t("runStartFailed", { reason: reason(done.error) }), { id: TOAST.run });
      return started.length;
    }
    const rest = targets.length - chosen.length;
    const text = s.plural("runStarted", started.length);
    if (failures === 0) toast(rest > 0 ? `${text} ${s.t("runRest", { rest })}` : text, { id: TOAST.run });
    return started.length;
  } finally {
    busy = false;
  }
}

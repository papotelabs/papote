// What a press on Run or Run all does. One scenario: `createRun`, ONE `startConversations` call (the
// shell shows its own go-ahead card; the conversation gets its own worktree), then
// `attachConversation` for its run, or `dropRun` when it did not start (a Cancel, an error). Two or
// more: `createBatch`, ONE conversation with ONE environment for all, `attachConversation` of every
// run to it, and `dropRun` of every run on a Cancel or a failure. A Cancel says nothing. The toasts
// are fixRun.ts's.

import { call, fail, reason, toast, type StartConversation } from "@papote/plugin/view";
import { RUN_ALL_MAX, type CreatedBatch, type CreatedRun } from "../shared/types.ts";
import { TOAST } from "./failures.ts";
import { attempt } from "./fixRun.ts";
import { readCreatedBatch, readCreatedRun } from "./model.ts";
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

/** Drops the pending run `runId` of each of `runs`, telling what could not be dropped. */
async function dropRuns(s: Strings, runs: readonly { name: string; runId: string }[]): Promise<void> {
  for (const { name, runId } of runs) {
    try {
      await call("dropRun", { runId });
    } catch (error) {
      fail(s.t("runKeepFailed", { name, reason: reason(error) }), { id: TOAST.run });
    }
  }
}

const drop = (s: Strings, prepared: readonly Prepared[]): Promise<void> =>
  dropRuns(s, prepared.map(({ target, created }) => ({ name: target.name, runId: created.runId })));

/**
 * Two or more scenarios: ONE `createBatch`, ONE conversation (so one environment) that plays them
 * all, and every run attached to it. A Cancel or a failure drops every run.
 */
async function runBatch(s: Strings, chosen: readonly Target[], rest: number): Promise<number> {
  const names = chosen.map((t) => t.name).join(", ");
  let batch: CreatedBatch;
  try {
    const answer = readCreatedBatch(await call("createBatch", { scenarios: chosen.map((t) => t.id) }));
    if (answer === null || answer.runIds.length !== chosen.length) throw new Error(s.t("unreadable"));
    batch = answer;
  } catch (error) {
    fail(s.t("runCreateFailed", { name: names, reason: reason(error) }), { id: TOAST.run });
    return 0;
  }
  const runs = batch.runIds.map((runId, i) => ({ runId, name: chosen[i]?.name ?? runId }));
  const done = await attempt([{ agent: TESTER, task: batch.task, title: batch.title }]);
  const conversation = "cancelled" in done ? undefined : done.started[0];
  if (!conversation) {
    await dropRuns(s, runs);
    if ("error" in done) fail(s.t("runStartFailed", { reason: reason(done.error) }), { id: TOAST.run });
    return 0;
  }
  let failures = 0;
  for (const run of runs) {
    try {
      await call("attachConversation", { runId: run.runId, conversation: { id: conversation.id, title: conversation.title } });
    } catch (error) {
      failures += 1;
      fail(s.t("runKeepFailed", { name: run.name, reason: reason(error) }), { id: TOAST.run });
    }
  }
  if (failures === 0) {
    const text = s.plural("runStarted", runs.length);
    toast(rest > 0 ? `${text} ${s.t("runRest", { rest })}` : text, { id: TOAST.run });
  }
  return runs.length;
}

/**
 * Starts a QA run for each of `targets` (the first {@link RUN_ALL_MAX}; the toast says when more
 * remain). One target: a conversation of its own. Two or more: all in one conversation. Answers
 * the number of runs started.
 */
export async function runScenarios(s: Strings, targets: readonly Target[]): Promise<number> {
  if (busy || targets.length === 0) return 0;
  busy = true;
  try {
    const chosen = targets.slice(0, RUN_ALL_MAX);
    if (chosen.length > 1) return await runBatch(s, chosen, targets.length - chosen.length);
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

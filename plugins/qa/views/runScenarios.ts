// What a press on Run or Run all does. One scenario: `createRun`, ONE `startConversations` call (the
// shell shows its own go-ahead card; the conversation gets its own worktree), then
// `attachConversation` for its run, or `dropRun` when it did not start (a Cancel, an error). Two or
// more: `createBatch`, ONE conversation with ONE environment for all, `attachConversation` of every
// run to it, and `dropRun` of every run on a Cancel or a failure. A Cancel says nothing. The toasts
// are fixRun.ts's.

import { call, fail, reason, toast, type StartConversation } from "@papote/plugin/view";
import type { CreatedBatch, CreatedRun } from "../shared/types.ts";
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

/**
 * Calls `each` for every run at once, not one after another (the backend takes them in turn): a
 * batch of many runs waits for one round of answers, not one per run. Answers how many failed.
 */
async function forEachRun<T>(runs: readonly T[], each: (run: T) => Promise<unknown>, failed: (run: T, error: unknown) => void): Promise<number> {
  const results = await Promise.all(runs.map(async (run) => {
    try {
      await each(run);
      return true;
    } catch (error) {
      failed(run, error);
      return false;
    }
  }));
  return results.filter((ok) => !ok).length;
}

/** Drops the pending run `runId` of each of `runs`, telling what could not be dropped. */
async function dropRuns(s: Strings, runs: readonly { name: string; runId: string }[]): Promise<void> {
  await forEachRun(runs, ({ runId }) => call("dropRun", { runId }), ({ name }, error) => {
    fail(s.t("runKeepFailed", { name, reason: reason(error) }), { id: TOAST.run });
  });
}

const drop = (s: Strings, prepared: readonly Prepared[]): Promise<void> =>
  dropRuns(s, prepared.map(({ target, created }) => ({ name: target.name, runId: created.runId })));

/**
 * Two or more scenarios: ONE `createBatch`, ONE conversation (so one environment) that plays them
 * all, and every run attached to it. A Cancel or a failure drops every run.
 */
async function runBatch(s: Strings, chosen: readonly Target[]): Promise<number> {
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
  const failures = await forEachRun(
    runs,
    (run) => call("attachConversation", { runId: run.runId, conversation: { id: conversation.id, title: conversation.title } }),
    (run, error) => fail(s.t("runKeepFailed", { name: run.name, reason: reason(error) }), { id: TOAST.run }),
  );
  if (failures === 0) toast(s.plural("runStarted", runs.length), { id: TOAST.run });
  return runs.length;
}

/**
 * Starts a QA run for each of `targets`, all of them. One target: a conversation of its own. Two
 * or more: all in one conversation. Answers the number of runs started.
 */
export async function runScenarios(s: Strings, targets: readonly Target[]): Promise<number> {
  if (busy || targets.length === 0) return 0;
  busy = true;
  try {
    if (targets.length > 1) return await runBatch(s, targets);
    const prepared = await prepare(s, targets);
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
    if (failures === 0) toast(s.plural("runStarted", started.length), { id: TOAST.run });
    return started.length;
  } finally {
    busy = false;
  }
}

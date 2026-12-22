// What the header's Run QA and the panel's Stop do, and how their presses end in toasts: approved,
// started, already running, changed since shown (the state is read again), refused with a reason.
// `approveAutomation` and `runAutomation` are the person's press: called first in the handler.

import { CallError, approveAutomation, call, fail, reason, runAutomation, started, toast } from "@papote/plugin/view";
import { AUTOMATION_KEY, asState, type Known, type RunQaLook } from "./automation.ts";
import { TOAST } from "./failures.ts";
import type { Strings } from "./strings.ts";

/** What a press needs of the tab. */
export interface RunQaHost {
  s: Strings;
  /** Keeps the state the shell answered, and draws. */
  put(next: Known): void;
  /** Reads the automation again, and draws it. */
  reread(): Promise<void>;
}

/** Presses Run QA (or Approve Run QA) as `look` says, on the state `known` shows. */
export async function pressRunQa(host: RunQaHost, known: Known, look: RunQaLook): Promise<void> {
  const state = known.state;
  if (look.act === null || state === null) return;
  const { s } = host;
  const act = look.act;
  try {
    if (act === "approve") {
      const done = await approveAutomation(AUTOMATION_KEY, state.hash);
      host.put({ ...known, state: asState(done.state) ?? state });
      toast(s.t("runApproved"), { id: TOAST.run });
      return;
    }
    const done = await runAutomation(AUTOMATION_KEY, state.hash);
    host.put({ ...known, state: asState(done.state) ?? state });
    if (done.started) started(s.t("runStarted"), { id: TOAST.run });
    else toast(s.t("runAlready"), { id: TOAST.run });
  } catch (error) {
    if (error instanceof CallError && error.code === "changed-since-shown") {
      await host.reread();
      toast(s.t("runChanged"), { id: TOAST.run });
      return;
    }
    fail(s.t(act === "approve" ? "approveFailed" : "runQaFailed", { reason: reason(error) }), { id: TOAST.run });
  }
}

/** Stops the QA run `runId` (none: only the automation runs) and the automation's run; tells how it ended. */
export async function stopRun(s: Strings, runId: string | undefined): Promise<void> {
  try {
    const answer = (await call("stopRun", runId === undefined ? {} : { runId })) as { run?: unknown; stoppedAutomation?: unknown } | null;
    const stopped = answer?.stoppedAutomation === true || (answer?.run !== null && answer?.run !== undefined);
    toast(s.t(stopped ? "stopped" : "stopNothing"), { id: TOAST.stop });
  } catch (error) {
    fail(s.t("stopFailed", { reason: reason(error) }), { id: TOAST.stop });
  }
}

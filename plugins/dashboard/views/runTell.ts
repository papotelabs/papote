// What an automated note's run tells in toasts when the person launched it (Run now; plugin
// authoring guide › Failures and starts go through toasts): its start at once, then, in the place
// of that toast (the note's own id), how it ended: updated, stopped by the person, or, in the
// danger tone, why it failed. The end is read from this computer's states (views/local.ts), which
// follow the core's events, so it is told whatever became of the panel that launched the run. A
// run Papote started by itself tells nothing: the panel's status line says how it went.

import { fail, started, toast } from "@papote/plugin/view";
import { automationToast } from "./failures.ts";
import type { Local } from "./local.ts";
import type { Words } from "./strings.ts";

/** The runs the person stopped from this page: their end is not a failure to tell. */
const stopped = new Set<string>();

/** The person pressed Stop on the run of `key` (`asked`, before the call: its event may come first), or that call failed. */
export function runStopped(key: string, asked = true): void {
  if (asked) stopped.add(key);
  else stopped.delete(key);
}

/**
 * Tells that the run of the note `key`, started at `from` (the core's clock), runs on, then its
 * end once the states say it: the last run is this one or a later one.
 */
export function tellRun(w: Words, local: Local, key: string, title: string, from: number): void {
  const id = automationToast(key);
  stopped.delete(key);
  started(w.t("runStarted", { title }), { id });
  let unwatch = (): void => {};
  let over = false;
  const look = (): void => {
    const state = local.known(key).state;
    if (over || state?.running) return;
    over = true;
    unwatch();
    const last = state?.last;
    // The note is gone, or turned off here: nothing ran to its end.
    if (!last || last.startedAt < from) return;
    if (last.ok) toast(w.t("runDone", { title }), { id });
    else if (stopped.delete(key)) toast(w.t("runStoppedHere", { title }), { id });
    else fail(last.error ? w.t("runFailed", { title, error: last.error }) : w.t("runFailedBare", { title }), { id });
  };
  unwatch = local.watch(key, look);
  // An event newer than the act's answer may already say it ended.
  look();
}

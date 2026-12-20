// How the Dashboard tab tells a failure (plugin authoring guide › Failures and starts go through
// toasts): never as text in its layout. A read that failed is a danger toast with why and Retry
// (`tell`), and its place says what is missing, in the muted colour, with Retry (`notLoaded` in a
// panel, `notLoadedPage` for the page). A change refused (a save that failed, a conflict, a limit, a
// draft that cannot be saved) is a toast too (`tellSave`), with no Retry: the file is read again
// and the person makes the change again on what is then shown. What a panel is (its plugin not
// added, the grant missing, a run that failed) is a state, drawn where it stands.
//
// Every write to the file shares one toast (`TOAST.save`): "Saving the dashboard…" once a write
// has run for SLOW_MS (`slowSave`), then its end in its place. An automated note's acts share one
// per note (`automationToast`): the run's start, then how it ended.

import { wordedTellers } from "@papote/plugin-common/failures";
import { SLOW_MS, fail, started, toast } from "@papote/plugin/view";
import type { ConversationFeed } from "./convFeed.ts";
import type { Outcome } from "./data.ts";
import type { Local } from "./local.ts";
import type { Key, Words } from "./strings.ts";

/** The toasts' ids: a failure told again replaces its toast, an end replaces its start. */
export const TOAST = {
  read: "dashboard-read",
  list: "dashboard-list",
  save: "dashboard-save",
  conversations: "dashboard-conversations",
  states: "dashboard-automation-states",
  outputs: "dashboard-outputs",
} as const;

/** The toast of the acts on the automated note `key`. */
export const automationToast = (key: string): string => `dashboard-automation-${key}`;

/** The places that could not load, in the Dashboard's words (`notLoaded` in a panel, `notLoadedPage` for the page), and Retry as a toast takes it. */
export const { again, notLoaded, notLoadedPage } = wordedTellers<Key>("retry");

/** Tells a failure: `retry` adds the Retry button; `lasting`, a bell entry (background reads that keep failing). */
export function tell(w: Words, id: string, text: string, retry?: () => void, lasting = false): void {
  fail(text, { id, ...(retry === undefined ? {} : { action: again(w, retry) }), ...(lasting ? { lasting } : {}) });
}

/**
 * Tells the reads the panels make by themselves when they fail, each with Retry: the automated
 * notes' states and outputs (views/local.ts) and the conversation panels' lists (views/convFeed.ts),
 * whose reads follow the core's events: one that keeps failing raises a bell entry (`lasting`).
 */
export function followReads(words: () => Words, local: Local, feed: ConversationFeed): void {
  local.onFailure = (what, reason) => {
    const w = words();
    tell(w, what === "states" ? TOAST.states : TOAST.outputs, w.t(what === "states" ? "statesFailed" : "outputsFailed", { reason }), () => local.again(true));
  };
  feed.onFailure = (reason, lasting) => {
    const w = words();
    tell(w, TOAST.conversations, w.t("convFailed", { reason: reason === "" ? w.t("convUnreadable") : reason }), () => feed.again(), lasting);
  };
}

/** Tells a change that was not saved. */
export function tellSave(text: string): void {
  fail(text, { id: TOAST.save });
}

/** Why a write was not done, as its toast says it: the conflict's own sentence, else `what` with the backend's words. */
export function refusal(w: Words, r: Exclude<Outcome, { ok: true }>, what: Key): string {
  return r.conflict ? w.t("conflict") : w.t(what, { reason: r.reason });
}

/**
 * Follows one write to the file: tells its start once it has run for SLOW_MS. Its `end` tells why
 * it was not done (`failure`; `told: false` when its caller is answered instead, unless the start
 * was told: its toast is then replaced), or "Dashboard saved" in place of a start that was told.
 */
export function slowSave(w: Words): { end(failure: string | null, told?: boolean): void } {
  let begun = false;
  const timer = setTimeout(() => {
    begun = true;
    started(w.t("saving"), { id: TOAST.save });
  }, SLOW_MS);
  return {
    end(failure, told = true) {
      clearTimeout(timer);
      if (failure === null) {
        if (begun) toast(w.t("saved"), { id: TOAST.save });
      } else if (told || begun) tellSave(failure);
    },
  };
}

// What the branch switcher tells in toasts (plugin authoring guide › Failures and starts go through
// toasts). A write that reaches a remote (fetch, pull, push) runs on, so its start is told at once;
// a switch, a create and a track end in a moment unless the checkout is large, so theirs is told
// only once they have run for SLOW_MS. The write's end takes the place of that toast (same id):
// what it came to, or, in the danger tone, why git refused it, with the way to Git › Changes when
// changes are in the way. Why the branch list was not read is a toast too, with Retry.

import { fail, navigate, started, toast } from "@papote/plugin/view";
import type { Refusal } from "../shared/branches.ts";
import { refusalBox, refusalWords, startedWords, type Action } from "./branchModel.ts";
import { CHANGES_ROUTE } from "./branchPanels.ts";
import type { Words } from "./strings.ts";

/** How long a switch may run before its start is told: most end sooner, and say nothing. */
export const SLOW_MS = 1000;

/** The writes that reach a remote. */
const REMOTE: ReadonlySet<Action["kind"]> = new Set<Action["kind"]>(["fetch", "pull", "push"]);

/** The end of a write whose start `tellWrite` told, or may yet tell. */
export interface Telling {
  /** It worked: `text` takes the place of the start's toast. A switch that ended before its start was told says nothing. */
  done(text: string): void;
  /** Git refused it, or the call failed: why, in place of the start's toast. */
  refused(refusal: Refusal): void;
}

/** Tells the start of `action` (now, or after SLOW_MS for a switch), and answers how to tell its end. */
export function tellWrite(w: Words, action: Action): Telling {
  const id = `git-branch-${action.kind}`;
  let told = false;
  const start = (): void => {
    told = true;
    started(startedWords(w, action), { id });
  };
  const timer = REMOTE.has(action.kind) ? null : setTimeout(start, SLOW_MS);
  if (timer === null) start();
  const stop = (): void => {
    if (timer !== null) clearTimeout(timer);
  };
  return {
    done(text) {
      stop();
      if (told) toast(text, { id });
    },
    refused(refusal) {
      stop();
      const open = { label: w.t("br.busy.open"), run: () => { navigate(CHANGES_ROUTE); } };
      // Git answers a refusal rather than failing the call: its sentence is the cause Investigate hands over.
      const cause = refusal.message === "" ? undefined : refusal.message;
      fail(refusalWords(w, action, refusal), refusalBox(w, action, refusal).changes ? { id, cause, action: open } : { id, cause });
    },
  };
}

/** Why the branch list was not read, with Retry; told again (a notice, the dropdown opened), it replaces its toast. */
export function tellNotRead(w: Words, why: string, retry: () => void): void {
  fail(why, { id: "git-branches", action: { label: w.t("retry"), run: retry } });
}

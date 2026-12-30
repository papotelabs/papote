// How the Runner's views tell a failure (plugin authoring guide › Failures and starts go through
// toasts; wiki: UI guidelines › Patterns, Whole-tab states): a read that failed is a danger toast
// with the reason and Retry, told once and not at each poll (the toolkit's `ReadTeller`); its place
// keeps what was read before, or says what is missing in the muted colour with Retry (`notLoaded`
// in a Dashboard panel, `notLoadedPage` in the tab). A refused action is a toast too, the tab's and
// a panel's: never text in the layout.

import { fail } from "@papote/plugin/view";
import { wordedTellers } from "@papote/plugin-common/failures";
import type { Key, Strings } from "./strings.ts";

/** The toasts' ids: a failure told again replaces its toast. `act`: the tab's actions, one id each (`runner-tab-act-start`). */
export const TOAST = {
  scripts: "runner-scripts",
  act: "runner-tab-act",
  runs: "runner-panel-runs",
  quick: "runner-quick-scripts",
  quickAct: "runner-quick-act",
  quickSave: "runner-quick-save",
} as const;

/** The tellers in the Runner's words: `again` is Retry as a `ReadTeller` takes it. */
export const { again, tell, notLoaded, notLoadedPage } = wordedTellers<Key>("retry");

/** The most of a toast's text the shell keeps: it cuts the rest with no "…". */
const TOAST_TEXT_MAX = 200;

/** `text` as a toast keeps it: whole up to 200 characters, else cut with "…", never through a surrogate pair. */
export function toastLine(text: string): string {
  if (text.length <= TOAST_TEXT_MAX) return text;
  return `${text.slice(0, TOAST_TEXT_MAX - 1).replace(/[\uD800-\uDBFF]$/, "").trimEnd()}…`;
}

/**
 * Tells what one action failed for, a line a script, in one danger toast `id`: the line alone, or
 * how many scripts failed and the first line, the whole list then the toast's cause (Investigate
 * hands it over). `retry` adds Retry.
 */
export function tellFailures(w: Strings, id: string, failures: readonly string[], retry?: () => void): void {
  const [first] = failures;
  if (first === undefined) return;
  const several = failures.length > 1;
  const text = several ? w.plural("failed.several", failures.length, { first }) : first;
  fail(toastLine(text), { id, ...(retry ? { action: again(w, retry) } : {}), ...(several ? { cause: failures.join("\n") } : {}) });
}

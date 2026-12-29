// How a script's state is drawn, in the list's rows and in the head of the selected script: an
// icon, a tone and words. Each builder takes what it shows, so none reads the tab's state.

import { el, iconOfState, toneOfState, type Child, type ElementNode, type StatusState, type Tone } from "@papote/plugin/view";
import { isLive, keyOf, shownOf, type Entry, type Shown } from "./model.ts";
import type { Key, Strings } from "./strings.ts";

/** A script's shown state on the shared vocabulary: the tone and icon come from the SDK's maps. */
const STATE: Record<Shown, StatusState> = {
  running: "running",
  stopping: "stopping",
  succeeded: "succeeded",
  failed: "failed",
  stopped: "stopped",
  never: "idle",
  "needs-ok": "warning",
  invalid: "error",
};

/** The two states whose mark says more than their state's: a lock for a script that needs its OK, an alert triangle for an invalid one. */
const ICON: Partial<Record<Shown, string>> = { "needs-ok": "lock", invalid: "triangle-alert" };

const WORD: Record<Shown, Key> = {
  running: "state.running",
  stopping: "state.stopping",
  succeeded: "state.succeeded",
  failed: "state.failed",
  stopped: "state.stopped",
  never: "state.never",
  "needs-ok": "state.needsOk",
  invalid: "state.invalid",
};

/** The state on the shared vocabulary. */
export function stateOf(s: Shown): StatusState {
  return STATE[s];
}

/** The icon of a state: its vocabulary's, or the one of the two that say more. */
export function stateIcon(s: Shown): string {
  return ICON[s] ?? iconOfState(STATE[s]);
}

export function stateTone(s: Shown): Tone {
  return toneOfState(STATE[s]);
}

/** The state alone, as a word (`failed`). */
export function stateWord(s: Shown, w: Strings): string {
  return w.t(WORD[s]);
}

/**
 * The state with its time: `running 12m` (the time is a `ui-time` the shell keeps right, so
 * nothing redraws for it), `failed 09:50`, `never run`.
 */
export function stateParts(e: Entry, w: Strings, now: number): Child[] {
  const s = shownOf(e);
  const word = stateWord(s, w);
  const run = e.run;
  if (!run || s === "needs-ok" || s === "invalid") return [word];
  if (isLive(run)) return [word, " ", el("ui-time", { at: run.startedAt, mode: "duration", precision: "minute" })];
  return [w.t("row.ended", { state: word, when: w.when(run.endedAt ?? run.startedAt, now) })];
}

/** The state as a badge on the shared vocabulary; without `now`, the state's word alone (a list row, whose name needs the room). */
export function stateBadge(e: Entry, w: Strings, now?: number): ElementNode {
  const s = shownOf(e);
  return el("ui-status", { state: stateOf(s), icon: ICON[s] }, now === undefined ? [stateWord(s, w)] : stateParts(e, w, now));
}

/** The key of the row of the script named `name`. */
export function nameKey(name: string): string {
  return `s:${keyOf(name)}`;
}

/** The row's key: the script's name folded, or the entry's place for one without a name. */
export function rowKey(e: Entry, index: number): string {
  return e.name !== null ? nameKey(e.name) : `i:${index}`;
}

/** What a row's ▶ / ■ do. */
export interface RowActions {
  start(name: string): void;
  stop(runId: string, name: string): void;
}

/** The row's ▶ (stopped), ■ (running) or nothing (Needs your OK, invalid, no name). */
function rowButton(e: Entry, w: Strings, busy: boolean, a: RowActions): ElementNode | null {
  if (!e.valid || e.name === null) return null;
  const name = e.name;
  if (isLive(e.run)) {
    const id = e.run?.id ?? "";
    return el("ui-icon-button", { icon: "square", size: "small", label: w.t("stop.named", { name }), disabled: busy || e.run?.state === "stopping" }, [], { press: () => a.stop(id, name) });
  }
  if (e.needsOk) return null;
  return el("ui-icon-button", { icon: "play", size: "small", label: w.t("start.named", { name }), disabled: busy }, [], { press: () => a.start(name) });
}

/**
 * One script of the list: its name, its state (a badge with the state's icon and word alone) and
 * ▶ / ■. The command line, and when the run ended or how long it has run, are in the selected
 * script's head: a list row is one line, and they squeezed the name out of it.
 */
export function scriptRow(e: Entry, index: number, w: Strings, busy: boolean, a: RowActions): ElementNode<"ui-list-item"> {
  const label = e.name ?? w.t("invalid.unnamed");
  const button = rowButton(e, w, busy, a);
  return el("ui-list-item", { index, key: rowKey(e, index), label }, [
    stateBadge(e, w),
    ...(button ? [button] : []),
  ]);
}

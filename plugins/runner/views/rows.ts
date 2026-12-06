// How a script's state is drawn, in the list's rows and in the head of the selected script: an
// icon, a tone and words. Each builder takes what it shows, so none reads the tab's state.

import { el, type ElementNode } from "@papote/plugin/view";
import { isLive, keyOf, shownOf, type Entry, type Shown } from "./model.ts";
import type { Key, Strings } from "./strings.ts";

type Tone = "neutral" | "primary" | "success" | "warning" | "danger";

// Icons the shell draws (shell/src/ui/lib/Icon.tsx); any other name shows its placeholder.
const ICON: Record<Shown, string> = {
  running: "loader",
  stopping: "loader",
  succeeded: "circle-check",
  failed: "circle-x",
  stopped: "circle-stop",
  never: "circle",
  "needs-ok": "lock",
  invalid: "triangle-alert",
};

const TONE: Record<Shown, Tone> = {
  running: "primary",
  stopping: "warning",
  succeeded: "success",
  failed: "danger",
  stopped: "neutral",
  never: "neutral",
  "needs-ok": "warning",
  invalid: "danger",
};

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

export function stateIcon(s: Shown): string {
  return ICON[s];
}

export function stateTone(s: Shown): Tone {
  return TONE[s];
}

/** The state alone, as a word (`failed`). */
export function stateWord(s: Shown, w: Strings): string {
  return w.t(WORD[s]);
}

/** The state with its time: `running 12 min`, `failed 09:50`, `never run`. */
export function stateText(e: Entry, w: Strings, now: number): string {
  const s = shownOf(e);
  const word = stateWord(s, w);
  const run = e.run;
  if (!run || s === "needs-ok" || s === "invalid") return word;
  if (isLive(run)) return w.t("row.live", { state: word, duration: w.age(now - run.startedAt) });
  return w.t("row.ended", { state: word, when: w.when(run.endedAt ?? run.startedAt, now) });
}

/** The state as a coloured badge. */
export function stateBadge(e: Entry, w: Strings, now: number): ElementNode {
  const s = shownOf(e);
  return el("ui-badge", { tone: stateTone(s), icon: stateIcon(s) }, [stateText(e, w, now)]);
}

/** The row's key: the script's name folded, or the entry's place for one without a name. */
export function rowKey(e: Entry, index: number): string {
  return e.name !== null ? `s:${keyOf(e.name)}` : `i:${index}`;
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
 * One script of the list: its state icon, name, state and ▶ / ■. The command line is in the
 * selected script's head: a list row is one line, and a long command squeezed the name out of it.
 */
export function scriptRow(e: Entry, index: number, w: Strings, now: number, busy: boolean, a: RowActions): ElementNode<"ui-list-item"> {
  const s = shownOf(e);
  const label = e.name ?? w.t("invalid.unnamed");
  const button = rowButton(e, w, busy, a);
  return el("ui-list-item", { index, key: rowKey(e, index), label, icon: stateIcon(s) }, [
    el("ui-badge", { tone: stateTone(s) }, [stateText(e, w, now)]),
    ...(button ? [button] : []),
  ]);
}

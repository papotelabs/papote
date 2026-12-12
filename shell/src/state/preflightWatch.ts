// The pre-flight's live state, for the whole page's life: the running conversations while a
// pre-flight dialog is open or an action waits for them, and that action once none run ("Install
// when they finish", "Restart when they finish"). Living here, not in a page, the wait goes on
// when the person leaves it. A dialog's own decision (go at once, or ask) is here too. Shared by
// the updater's Install and restart (ui/settings/UpdatePreflight.tsx) and the dev loop's Rebuild
// and restart (ui/frame/DevRestartHost.tsx).

import { createEffect, createRoot, createSignal, on, onCleanup, untrack, type Accessor } from "solid-js";
import { connection, topics, workspaces } from "./client";
import { createRunningWatch } from "./runningWatch";
import { updates } from "./updateClient";
import { preflightDecision } from "./updates";

/**
 * An action that waits for every turn to finish: `run` must end `waiting` before it returns, and
 * `cancel` ends it without acting.
 */
export interface ClearWaiter {
  waiting: Accessor<boolean>;
  run: () => void;
  cancel: () => void;
}

/**
 * Once no turn is working: runs the first waiter registered that waits, and cancels the other
 * waiting ones. Both actions end Papote (the update installs and restarts it, the dev loop
 * rebuilds and restarts it), so running two would race; the updater's, registered at load, wins.
 */
export function runFirstClearWaiter(list: readonly ClearWaiter[]): void {
  const waiting = list.filter((w) => w.waiting());
  const [first, ...rest] = waiting;
  if (first === undefined) return;
  for (const w of rest) w.cancel();
  first.run();
}

const [holders, setHolders] = createSignal(0);
const [waiters, setWaiters] = createSignal<readonly ClearWaiter[]>([]);

/** Adds an action run once no turn is working, each time its `waiting()` holds then. */
export function registerClearWaiter(waiter: ClearWaiter): void {
  setWaiters((list) => [...list, waiter]);
}

export const preflightWatch = createRoot(() => {
  const active = () => holders() > 0 || waiters().some((w) => w.waiting());
  const watch = createRunningWatch(topics, () => workspaces, active, () => connection.isReady());
  createEffect(() => {
    if (watch().kind !== "clear") return;
    // Tracks each wait, so one armed while nothing runs goes too. Each `run` and `cancel` ends
    // its wait first, so this acts once.
    const list = waiters();
    if (!list.some((w) => w.waiting())) return;
    untrack(() => { runFirstClearWaiter(list); });
  });
  return watch;
});

registerClearWaiter({
  waiting: () => updates.state.installWhenClear,
  run: () => { void updates.install(); },
  cancel: () => { updates.cancelInstallWhenClear(); },
});

/** Holds the watch while a view needs it (a pre-flight dialog); call what it returns to let go. */
export function holdPreflightWatch(): () => void {
  setHolders((n) => n + 1);
  let held = true;
  return () => {
    if (!held) return;
    held = false;
    setHolders((n) => n - 1);
  };
}

/**
 * For a pre-flight dialog, called in its component: holds the watch while it is mounted, and on
 * the watch's first answer decides once. Nothing running: `onClear`, which goes at once. Else
 * `onAsk`, for the dialog to open. Later answers only redraw the dialog's list, so a turn ending
 * while it is open does not act behind the person's back.
 */
export function decidePreflight(onClear: () => void, onAsk: () => void): void {
  onCleanup(holdPreflightWatch());
  let decided = false;
  createEffect(on(preflightWatch, (pf) => {
    const decision = preflightDecision(pf);
    if (decided || decision === "wait") return;
    decided = true;
    if (decision === "go") onClear();
    else onAsk();
  }));
}

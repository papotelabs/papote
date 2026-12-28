// A plugin view that fails in the top bar (a status item with `area: "header"` or `"workspace"`,
// StatusItems.tsx): the bar has no room for the failure line the other slots show, and a view
// there often fails for a passing reason (its plugin restarting as the window opens). So such a
// view is started again once, by itself, before its failure shows; the allowance comes back once
// the view has stayed drawn RAN_WELL_MS, or when the person presses Reload: never a loop. And a
// plugin view that fails in several places of the bar shows one failure (BarViewFailed.tsx), whose
// Reload starts them all again.

import { createEffect, createSignal, onCleanup, untrack, type Accessor } from "solid-js";
import type { ViewState } from "../../plugins/runtimeTypes";

/** A view that stayed drawn this long has run well: its next failure is retried once again. */
export const RAN_WELL_MS = 10_000;

type Failed = Extract<ViewState, { kind: "failed" }>;

export interface AutoRetry {
  /** The failure to show; none while the automatic retry is still to come. */
  failed: Accessor<Failed | null>;
  /** The person's Reload: the view starts again, with its automatic retry back. */
  reload: () => void;
}

/** One automatic `reload` of a view whose `state` turns failed while `enabled` (drawn in the top bar). */
export function createAutoRetry(o: { enabled: Accessor<boolean>; state: Accessor<ViewState>; reload: () => void }): AutoRetry {
  const [left, setLeft] = createSignal(1);
  createEffect(() => {
    const s = o.state();
    if (!o.enabled()) return;
    if (s.kind === "failed" && untrack(left) > 0) {
      setLeft(0);
      o.reload();
    } else if (s.kind === "running" && s.drawn && untrack(left) === 0) {
      const timer = setTimeout(() => setLeft(1), RAN_WELL_MS);
      onCleanup(() => { clearTimeout(timer); });
    }
  });
  return {
    failed: () => {
      const s = o.state();
      return s.kind === "failed" && !(o.enabled() && left() > 0) ? s : null;
    },
    reload: () => {
      setLeft(1);
      o.reload();
    },
  };
}

interface Claim {
  key: string;
  reload: () => void;
}

/** The failures the bar holds now, in the order they came. */
const [claims, setClaims] = createSignal<readonly Claim[]>([]);

/**
 * Declares a failure of the view `key` (its plugin and view path) in the bar, for as long as the
 * calling component lives. Answers whether this one is the one to draw (the first of its key),
 * and a Reload that starts every view of the key again.
 */
export function claimBarFailure(key: string, reload: () => void): { shown: Accessor<boolean>; reloadAll: () => void } {
  const mine: Claim = { key, reload };
  setClaims((all) => [...all, mine]);
  onCleanup(() => { setClaims((all) => all.filter((c) => c !== mine)); });
  return {
    shown: () => claims().find((c) => c.key === key) === mine,
    reloadAll: () => { for (const c of claims().filter((x) => x.key === key)) c.reload(); },
  };
}

// The DEV pill's rules (ui/frame/DevPill.tsx; mockup dev-build-marker): whether a rebuild is
// needed, which the pill shows with a dot and says in its name, and what its menu's items are
// (Rebuild and restart, Reload window, Show last failed build log), each with why it is disabled.
//
// A rebuild is needed, in the dev loop only (`dev_loop_status` active), when
// - this launch runs the previous build because the rebuild failed (`buildFailedLog`), or
// - an agent asked for a restart (`papote.request_restart`: a bell entry whose button is the app
//   action `dev-restart`) since this launch began. Only a restart answers such a request: reading
//   its entry, or pressing its button and then Cancel, leaves the old build running, so neither
//   clears it. The restart does: the next launch began after the entry was raised.
// The entries are the bell's loaded ones (its newest page, and what came since).
//
// Pure: the dev loop's state, the bell's entries and the launch's time are given.

import type { NotificationParams } from "@bindings/NotificationParams";
import { notifyTarget } from "./cardOutcomes";
import { restartBlock, type DevLoopState } from "./devLoop";
import { dl, restartBlockText } from "./devLoopStrings";

/** Why a rebuild is needed; both can hold. */
export interface RebuildNeed {
  /** The rebuild failed: this launch runs the previous build. */
  failed: boolean;
  /** An agent asked for a restart since this launch began. */
  requested: boolean;
}

/**
 * When this launch began: the time `stored` in the tab's session by its first page load, else
 * `now`, which `keep` then stores. A stored time that does not read as a past time is replaced.
 */
export function launchTime(stored: string | null, now: number, keep: (at: string) => void): number {
  const at = stored === null || stored.trim() === "" ? Number.NaN : Number(stored);
  if (Number.isFinite(at) && at > 0 && at <= now) return at;
  keep(String(now));
  return now;
}

/** Whether an entry raised at `since` or later asks for a restart (the app action `dev-restart`). */
export function restartRequested(entries: readonly NotificationParams[], since: number): boolean {
  return entries.some((e) => e.kind === "notify" && e.at >= since && e.action !== undefined && notifyTarget(e.action).kind === "app");
}

/** Why a rebuild is needed now; nothing outside the dev loop, where no restart can answer it. */
export function rebuildNeed(state: Pick<DevLoopState, "active" | "buildFailedLog">, entries: readonly NotificationParams[], since: number): RebuildNeed {
  if (!state.active) return { failed: false, requested: false };
  return { failed: state.buildFailedLog !== null, requested: restartRequested(entries, since) };
}

/** What the pill's dot tells: the failed rebuild first, then the restart asked for; null without a dot. */
export function pillMark(need: RebuildNeed): "failed" | "requested" | null {
  if (need.failed) return "failed";
  return need.requested ? "requested" : null;
}

/** The pill's accessible name and tooltip: what it is, and why it is marked. */
export function pillLabel(need: RebuildNeed): string {
  const mark = pillMark(need);
  if (mark === "failed") return dl("pill.failed");
  return mark === "requested" ? dl("pill.requested") : dl("pill.title");
}

/** One item of the pill's menu: whether it can be chosen, and its second line (why not, or what it answers). */
export interface DevMenuItem {
  disabled: boolean;
  detail: string | null;
}

/**
 * The menu's items that depend on the dev loop. Rebuild and restart is disabled outside the loop
 * and while Papote restarts, as its button on a card is (`restartBlock`); the log's item is
 * enabled only when this launch has a failed rebuild's log, whose path is then its second line.
 */
export function devMenu(state: Pick<DevLoopState, "active" | "phase" | "buildFailedLog">, need: RebuildNeed): { restart: DevMenuItem; log: DevMenuItem } {
  const blocked = restartBlockText(restartBlock(state));
  return {
    restart: { disabled: blocked !== null, detail: blocked ?? restartDetail(state.phase, need) },
    log: state.buildFailedLog === null ? { disabled: true, detail: dl("pill.noLog") } : { disabled: false, detail: state.buildFailedLog },
  };
}

/** Under an enabled Rebuild and restart: the wait it is in, else why a rebuild is needed. */
function restartDetail(phase: DevLoopState["phase"], need: RebuildNeed): string | null {
  if (phase === "waiting") return dl("pill.waiting");
  if (need.requested) return dl("pill.asked");
  return need.failed ? dl("pill.previous") : null;
}

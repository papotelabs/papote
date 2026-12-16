// Check now on Settings › General's Papote card (wiki: Updates and distribution › Where it shows):
// the person is asked whether the plugins are checked too. Papote only is Papote's own check
// (state/updateClient.ts), as before. Papote and plugins runs it with Check now over every plugin
// source (`plugin.sourceCheck` without an id), waits for those checks to end, then, when an update
// is on offer (a plugin's or Papote's own), opens Update all's one confirmation
// (state/updateRun.ts): nothing is installed without it.
//
// `plugin.sourceCheck` answers at once; each source's end is a `plugin.sourcesChanged` that moves
// its `lastChecked`. The wait is over when every source the server checks has moved, or after
// SOURCE_CHECK_WAIT_MS. A refusal (plugin updates off in Settings › Experimental, -32008) is no
// failure: the check is Papote's alone then, and nothing is offered. The card's instance, wired to
// the stores and Update all, is state/checkNowRun.ts's.

import type { SourceView } from "@bindings/SourceView";
import { createEffect, createRoot, createSignal, type Accessor } from "solid-js";
import { connection } from "./client";
import { loadSources, sourcesState, watchSources } from "./pluginSources";
import { loadUpdates } from "./pluginUpdates";

/** What Check now checks: Papote and the plugins' sources, or Papote alone. */
export type CheckScope = "papote-and-plugins" | "papote";

/** The longest wait for the sources' checks: each has its own, shorter, timeouts on the server. */
export const SOURCE_CHECK_WAIT_MS = 60_000;

/**
 * Whether Check now over every source reads `source`: enabled, a TUF repository (a local folder
 * is read in place, never checked), and configured. As the server's `CheckJob::checkable`. Pure.
 */
export function checkedByServer(source: SourceView): boolean {
  return source.enabled && source.kind !== "local-folder" && source.state !== "not-configured" && source.state !== "off";
}

/** Each source the check reads, with its last check before it started. Pure. */
export function checksBefore(sources: readonly SourceView[]): Map<string, number | null> {
  const before = new Map<string, number | null>();
  for (const s of sources) if (checkedByServer(s)) before.set(s.id, s.lastChecked);
  return before;
}

/**
 * Whether every source of `before` was checked since: its `lastChecked` moved, or it is gone or
 * no longer checked (removed, turned off). Pure.
 */
export function checksEnded(before: ReadonlyMap<string, number | null>, sources: readonly SourceView[]): boolean {
  for (const [id, last] of before) {
    const now = sources.find((s) => s.id === id);
    if (now !== undefined && checkedByServer(now) && now.lastChecked === last) return false;
  }
  return true;
}

/** Resolves once `ended()` holds, or after `timeoutMs`. Reactive on what `ended` reads. */
export function whenEnded(ended: () => boolean, timeoutMs: number): Promise<void> {
  return new Promise((resolve) => {
    createRoot((dispose) => {
      let done = false;
      const finish = () => {
        if (done) return;
        done = true;
        clearTimeout(timer);
        resolve();
        queueMicrotask(dispose);
      };
      const timer = setTimeout(finish, timeoutMs);
      createEffect(() => { if (ended()) finish(); });
    });
  });
}

/**
 * Check now over every plugin source, then the offers read again once each check ended (or the
 * wait ran out). False when the server refused it, or the sources could not be read: no plugin
 * was checked.
 */
export async function checkPluginSources(timeoutMs = SOURCE_CHECK_WAIT_MS): Promise<boolean> {
  // Kept current while the checks run: each one's end is a `plugin.sourcesChanged`.
  const stop = watchSources();
  try {
    await loadSources();
    if (sourcesState.load.status !== "ready") return false;
    const before = checksBefore(sourcesState.sources);
    try {
      await connection.request("plugin.sourceCheck", {});
    } catch {
      return false;
    }
    await whenEnded(() => checksEnded(before, sourcesState.sources), timeoutMs);
    await loadUpdates();
    return true;
  } finally {
    stop();
  }
}

export interface CheckNowDeps {
  /** Papote's own check; it keeps one check in flight itself. */
  checkPapote: () => Promise<void>;
  /** The plugins' sources checked, resolved once those checks ended; false when none was. */
  checkPlugins: () => Promise<boolean>;
  /** An update is on offer now: a plugin's, or Papote's own. */
  hasUpdates: () => boolean;
  /** Opens Update all's confirmation. */
  offerUpdates: () => void;
}

export interface CheckNow {
  /** A check of Papote and the plugins is under way: Check now waits. */
  running: Accessor<boolean>;
  run: (scope: CheckScope) => Promise<void>;
}

export function createCheckNow(deps: CheckNowDeps): CheckNow {
  const [running, setRunning] = createSignal(false);
  const run = async (scope: CheckScope): Promise<void> => {
    if (running()) return;
    if (scope === "papote") {
      await deps.checkPapote();
      return;
    }
    setRunning(true);
    try {
      // Papote's failure is the card's to say (its store keeps it); the plugins' offers still count.
      const [, plugins] = await Promise.all([deps.checkPapote().catch(() => undefined), deps.checkPlugins().catch(() => false)]);
      // Refused: it was Papote's check alone, which offers nothing beyond the card's own buttons.
      if (plugins && deps.hasUpdates()) deps.offerUpdates();
    } finally {
      setRunning(false);
    }
  };
  return { running, run };
}

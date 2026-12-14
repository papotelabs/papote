// Papote's own update as the last step of Update all (wiki: Updates and distribution › Updates and
// the policy, "Papote itself"): listed when the update store has one, then downloaded and installed
// through that store (state/updateClient.ts), as the digest toast's Update now does: the install
// waits until no turn is working (state/preflightWatch.ts), then closes and restarts Papote.

import { createEffect, createRoot } from "solid-js";
import { updatesOn } from "./experimental";
import { papoteOutcome, papoteUpdateOf, type PapoteOutcome, type PapoteUpdate } from "./papoteUpdateItem";
import { settingsHref } from "./routes";
import { updates } from "./updateClient";

/** Papote's update Update all would take now, or null. Reactive. */
export function papoteUpdate(): PapoteUpdate | null {
  return papoteUpdateOf(updates.state.desktop, updatesOn(), updates.state.status);
}

/**
 * Downloads Papote's update if it is not in yet, then installs it once no turn is working.
 * Resolves with how it ended when it failed, waits for turns, or was ended elsewhere; when the
 * install goes, Papote closes and it never resolves.
 *
 * After it resolved with `waiting`, the store stays watched until the install ends otherwise than
 * by restarting Papote: `later` then gets how (a failure, or the update ended elsewhere), once, and
 * the watch stops. Without `later` the watch stops at the wait.
 */
export async function runPapoteUpdate(later?: (outcome: PapoteOutcome) => void): Promise<PapoteOutcome> {
  // Loaded here, not with this module: Update all's state (state/updateRun.ts) stays free of the
  // workspaces' subscriptions the pre-flight reads.
  const { preflightWatch } = await import("./preflightWatch");
  await updates.updateNow();
  return new Promise((resolve) => {
    createRoot((dispose) => {
      let answered = false;
      let settled = false;
      createEffect(() => {
        const pf = preflightWatch().kind;
        const outcome = papoteOutcome(updates.state, pf === "running" || pf === "unknown");
        if (outcome === null || settled) return;
        // Still waiting, already said: the install goes on holding, nothing new to report.
        if (answered && outcome.kind === "waiting") return;
        if (!answered) {
          answered = true;
          resolve(outcome);
          if (outcome.kind === "waiting" && later !== undefined) return;
        } else {
          later?.(outcome);
        }
        // Disposed after this run, as state/pluginUpdateNews.ts's wait is; a second answer meanwhile changes nothing.
        settled = true;
        queueMicrotask(dispose);
      });
    });
  });
}

/** Opens Settings › General, where Papote's update shows its state (the router loaded then, as the pre-flight is). */
export function openGeneral(): void {
  void import("./router").then(({ framedWorkspace, navigate }) => { navigate(settingsHref("papote/updates", framedWorkspace())); });
}

// The dev loop's wiring for the page's life (state/devLoop.ts holds the rules): the one controller,
// its wait for the working turns (state/preflightWatch.ts), a toast when a restart is refused, and
// at boot the failed rebuild's toast, once per launch, with Open log.
//
// The toast's detail is the log's first compiler error (`firstError`, from the app), else the
// log's path; Open log asks the app to open the log (`dev_open_build_log`, main window only), as
// the DEV pill's menu does (ui/frame/DevPill.tsx). It also keeps when this launch began, which
// tells the pill whether a restart an agent asked for is still to do.

import { createEffect, createRoot, on } from "solid-js";
import { buildFailedDetail, createBuildFailedNotice, createDevLoop, rejectionText } from "./devLoop";
import { launchTime } from "./devPill";
import { dl } from "./devLoopStrings";
import { isTauri } from "./external";
import { readStored, tabStorage, writeStored } from "./browserStorage";
import { registerClearWaiter } from "./preflightWatch";
import { tauriBridge } from "./tauriBridge";
import { TOAST_MAX_MS } from "./toastList";
import { toasts } from "./toasts";

export const devLoop = createDevLoop(isTauri() ? tauriBridge : null);

/** The toasts' owner; a newer one of the same key replaces the one shown. */
const OWNER = {};
/** The tab's memory of the failed rebuild already told, by its log's path. */
const TOLD_KEY = "papote.devLoop.buildFailedTold";
/** The tab's memory of when this launch's page first loaded. */
const LAUNCH_KEY = "papote.devLoop.launchedAt";

/**
 * When this launch began, as the page can tell: its first load in the tab's session, which a
 * reload of the window keeps and the next launch starts anew. A restart asked since then is one
 * this build has not answered (state/devPill.ts).
 */
export const launchedAt = launchTime(readStored(LAUNCH_KEY, tabStorage()), Date.now(), (at) => { writeStored(LAUNCH_KEY, at, tabStorage()); });

let started = false;

/** From boot, once: asks the app whether it runs in its dev loop, and wires the rest. */
export function startDevLoop(): void {
  if (started) return;
  started = true;
  registerClearWaiter({
    waiting: () => devLoop.state.phase === "waiting",
    run: () => { void devLoop.restartNow(); },
    cancel: () => { devLoop.cancel(); },
  });
  createRoot(() => {
    createEffect(on(() => devLoop.state.error, (error) => {
      if (error === null) return;
      toasts.pushView(OWNER, "restart-failed", "Papote", { text: dl("act.failed", { message: error }), tone: "danger", timeoutMs: TOAST_MAX_MS, cause: error }, null);
    }, { defer: true }));
  });
  const tell = createBuildFailedNotice(
    showBuildFailed,
    (log) => readStored(TOLD_KEY, tabStorage()) === log,
    (log) => { writeStored(TOLD_KEY, log, tabStorage()); },
  );
  void devLoop.load().then(tell);
}

function showBuildFailed(log: string, firstError: string | undefined): void {
  toasts.pushApp(
    OWNER,
    "build-failed",
    {
      title: dl("failed.title"),
      detail: buildFailedDetail(log, firstError, (path) => dl("failed.detail", { path })),
      tone: "danger",
      action: dl("failed.open"),
    },
    () => { void openBuildLog(); },
  );
}

/** Loads the page again, in the same launch: the DEV pill's Reload window. Nothing is rebuilt. */
export function reloadWindow(): void {
  window.location.reload();
}

/** Asks the app to open the failed rebuild's log; a refusal is told in a toast. The toast's Open log and the DEV pill's menu. */
export async function openBuildLog(): Promise<void> {
  // The build log is a file of the app's own machine; a browser has no app to ask.
  if (!isTauri()) return;
  try {
    await (await tauriBridge()).invoke<null>("dev_open_build_log");
  } catch (err) {
    toasts.pushView(OWNER, "open-log-failed", "Papote", { text: dl("failed.openFailed", { message: rejectionText(err) }), tone: "danger", timeoutMs: TOAST_MAX_MS, cause: rejectionText(err) }, null);
  }
}

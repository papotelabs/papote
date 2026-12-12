// The dev loop's pre-flight (mockup restart-request.html, #rr-preflight), mounted for the page's
// life: while a Rebuild and restart press is being decided (state/devLoop.ts, phase `checking`),
// it reads every workspace's conversations; none working, it restarts at once and draws nothing;
// some working (or a workspace unreadable), it opens the shared pre-flight dialog with "Restart
// when they finish" (the default), "Restart now" (they become interrupted, and resumable) and
// Cancel.

import { Show, createSignal, onCleanup } from "solid-js";
import { devLoop } from "../../state/devLoopStart";
import { dl, workingHeading } from "../../state/devLoopStrings";
import { decidePreflight } from "../../state/preflightWatch";
import { PreflightDialog, type PreflightWords } from "./PreflightDialog";

/** How often the dialog's "last change" times move on. */
const NOW_TICK_MS = 30_000;

export function DevRestartHost() {
  return (
    <Show when={devLoop.state.phase === "checking"}>
      <DevRestartPreflight />
    </Show>
  );
}

function DevRestartPreflight() {
  const [shown, setShown] = createSignal(false);
  const [now, setNow] = createSignal(Date.now());
  const timer = setInterval(() => setNow(Date.now()), NOW_TICK_MS);
  onCleanup(() => { clearInterval(timer); });
  decidePreflight(
    () => { void devLoop.restartNow(); },
    () => { setShown(true); },
  );
  return (
    <PreflightDialog
      open={shown()}
      words={WORDS}
      now={now}
      dialog="dev-restart-preflight"
      actions={{ wait: "restart-when-clear", now: "restart-now" }}
      onWait={() => { devLoop.waitForClear(); }}
      onNow={() => { void devLoop.restartNow(); }}
      onClose={() => { devLoop.cancel(); }}
    />
  );
}

const WORDS: PreflightWords = {
  title: dl("pf.title"),
  heading: workingHeading,
  meta: (c, ago) => dl("pf.meta", { workspace: c.workspaceName, ago }),
  unknown: (names) => dl("pf.unknown", { workspaces: names.join(", ") }),
  clear: dl("pf.clear"),
  wait: dl("pf.wait"),
  waitNote: (whom) => dl("pf.waitNote", { whom }),
  now: dl("pf.now"),
  nowNote: dl("pf.nowNote"),
  nowNoteClear: dl("pf.nowNoteClear"),
  cancel: dl("pf.cancel"),
};

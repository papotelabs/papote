// **Detect again** under a plugin's "What it may touch", for a plugin granted programs: the same
// call as the store page's (`detectPrograms`, `plugin.detectPrograms`), so the "Not found on PATH
// when granted" lines of the Granted list follow what is on this machine now. It only looks again
// at the programs already granted; a program that was removed comes back with **Grant again**.

import { Show, createSignal } from "solid-js";
import { messageOf } from "../../state/client";
import { pl } from "../../state/pluginLifeStrings";
import { detectPrograms } from "../../state/programs";
import { Button } from "../lib";
import { PP_NOTE } from "./pluginPageLook";
import { ps } from "./permissionStrings";

export function GrantsDetect(props: { workspace: string; plugin: string; onDetected: () => void }) {
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const [done, setDone] = createSignal(false);
  const detect = async () => {
    setBusy(true);
    setError(null);
    setDone(false);
    try {
      await detectPrograms(props.workspace, props.plugin);
      setDone(true);
      props.onDetected();
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div class="flex flex-wrap items-center gap-2" data-part="detect-programs">
      <Button icon="refresh-cw" disabled={busy()} data-action="detect-programs" onPress={() => void detect()}>
        {busy() ? pl("prog.detecting") : pl("prog.detect")}
      </Button>
      <span class={PP_NOTE}>{done() ? ps("grants.detected") : ps("grants.detectNote")}</span>
      <Show when={error()}>
        {(m) => <p class="m-0 text-xs text-bad-text" role="alert">{pl("prog.detectFailed", { message: m() })}</p>}
      </Show>
    </div>
  );
}

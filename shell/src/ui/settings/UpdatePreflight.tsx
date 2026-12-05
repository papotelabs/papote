// The pre-flight of Install and restart (wiki: Updates and distribution › Where it shows; mockup
// settings-general, #preflight). Mounted when the person presses Install and restart: it reads
// every workspace's conversations; none running, it installs at once and draws nothing; some
// running (or a workspace unreadable), it opens the shared pre-flight dialog
// (ui/frame/PreflightDialog.tsx) with "Install when they finish" (the default) and "Install now".
//
// Not drawn: the mockup's "plugin isn't ready" section. Plugin contract versions are not built,
// so no plugin can be told incompatible yet.

import { createSignal, type Accessor } from "solid-js";
import { decidePreflight } from "../../state/preflightWatch";
import { runningHeadingText } from "../../state/updateStrings";
import { updates } from "../../state/updateClient";
import { PreflightDialog, type PreflightWords } from "../frame/PreflightDialog";

export function UpdatePreflight(props: { version: string; now: Accessor<number>; onClose: () => void }) {
  const [shown, setShown] = createSignal(false);
  const close = () => { props.onClose(); };
  const installNow = () => { close(); void updates.install(); };
  // Nothing running installs at once; else the dialog opens (state/preflightWatch.ts).
  decidePreflight(installNow, () => { setShown(true); });
  return (
    <PreflightDialog
      open={shown()}
      words={words(props.version)}
      now={props.now}
      dialog="update-preflight"
      actions={{ wait: "install-when-clear", now: "install-now" }}
      onWait={() => { updates.installWhenClear(); close(); }}
      onNow={installNow}
      onClose={close}
    />
  );
}

function words(version: string): PreflightWords {
  return {
    title: `Install Papote ${version}?`,
    heading: runningHeadingText,
    meta: (c, ago) => `${c.workspaceName} · running · last change ${ago}`,
    unknown: (names) => `Papote cannot tell whether conversations are running in ${names.join(", ")}. If one is, installing now stops it.`,
    clear: "No conversation is running now.",
    wait: "Install when they finish",
    waitNote: (whom) => `Papote waits for ${whom}, then installs.`,
    now: "Install now",
    nowNote: "They stop; you can resume them.",
    nowNoteClear: "Papote closes, installs and reopens.",
    cancel: "Cancel",
  };
}

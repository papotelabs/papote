// The Docker tab's prompts: the confirmations asked before the engine stops or a compose file is
// brought up. Each takes what it shows and what its answer does, so none reads the tab's state.

import { el, type ElementNode } from "@papote/plugin/view";
import { plain } from "./answers.ts";
/** Asks before `docker compose up` runs `file` as the person: a cloned repository's file may mount
 * any folder, run privileged or use the host's network. */
export function confirmUpDialog(file: string, confirm: () => void, close: () => void): ElementNode {
  const text = `docker compose up runs ${plain(file)} as you: it can mount any folder of this computer (your home, ~/.ssh), run privileged containers and use the host's network. Bring it up only if you trust that file.`;
  return el("ui-confirm", { open: true, title: `Bring up ${plain(file)}?`, text, confirmLabel: "Bring up" }, [], { confirm, close });
}

/** Asks before the engine stops: every container of the machine stops with it. */
export function confirmStopDialog(confirm: () => void, close: () => void): ElementNode {
  return el(
    "ui-confirm",
    { open: true, title: "Stop the engine?", text: "Every container on this machine stops with it, not only this workspace's.", confirmLabel: "Stop engine", tone: "danger" },
    [],
    { confirm, close },
  );
}

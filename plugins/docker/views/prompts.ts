// The Docker tab's prompts: the confirmations asked before the engine stops or a compose file is
// brought up. Each takes what it shows and what its answer does, so none reads the tab's state.

import { el, type ElementNode } from "@papote/plugin/view";
import { plain } from "./answers.ts";
import type { Strings } from "./strings.ts";

/** Asks before `docker compose up` runs `file` as the person: a cloned repository's file may mount
 * any folder, run privileged or use the host's network. */
export function confirmUpDialog(w: Strings, file: string, confirm: () => void, close: () => void): ElementNode {
  const shown = plain(file);
  return el("ui-confirm", { open: true, title: w.t("up.confirmTitle", { file: shown }), text: w.t("up.confirmText", { file: shown }), confirmLabel: w.t("up.confirmLabel") }, [], { confirm, close });
}

/** Asks before the engine stops: every container of the machine stops with it. */
export function confirmStopDialog(w: Strings, confirm: () => void, close: () => void): ElementNode {
  return el(
    "ui-confirm",
    { open: true, title: w.t("stop.confirmTitle"), text: w.t("stop.confirmText"), confirmLabel: w.t("stop.confirmLabel"), tone: "danger" },
    [],
    { confirm, close },
  );
}

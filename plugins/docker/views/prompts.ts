// The Docker tab's prompts: what a missing program's empty state offers, and the confirmations
// asked before the engine stops or a compose file is brought up. Each takes what it shows and what
// its answer does, so none reads the tab's state.

import { el, type Child, type ElementNode } from "@papote/plugin/view";
import { plain } from "./answers.ts";

/** Settings › Docker, at the Docker command setting (the shell rings the row a fragment names). */
const SETTINGS = "papote:settings/plugins/docker#setting-command";
/** Docker's store page, at Detect again, which grants a program installed since the plugin was added. */
const DETECT = "papote:settings/marketplace/docker#detect-programs";

/**
 * What a "missing" answer offers, the one step that cures it: a Docker command setting naming
 * another program is changed in Settings; a program not granted or not found is granted by
 * Detect again on Docker's Marketplace page, once it is installed.
 */
export function missingLinks(message: string): Child[] {
  if (message.includes("Docker command setting")) {
    return [el("ui-link", { href: SETTINGS }, ["Open the Docker command setting and choose docker or podman"])];
  }
  return [
    el("ui-text", { size: "small" }, ["Once Docker (or Podman) is installed, open Docker's Marketplace page and press Detect again: Papote finds the program and lets this plugin run it."]),
    el("ui-link", { href: DETECT }, ["Open Detect again"]),
  ];
}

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

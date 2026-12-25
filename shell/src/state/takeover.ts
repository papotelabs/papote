// What power plugins change in Papote's interface now (plugins/takeover.ts), followed live: the
// plugins of the workspace the window shows (a tab of it, or a Settings page about it), read from
// its plugins topic, and nothing in safe mode. Held for the shell's life once first read, so every
// Replaceable, InjectPlace, style and module reads one subscription.

import { createEffect, createMemo, createRoot, type Accessor } from "solid-js";
import { NO_TAKEOVER, anyTakeover, computeTakeover, conflictLine, sameTakeover, type Takeover } from "../plugins/takeover";
import { pageCodeAllowed } from "./pageCode";
import { usePlugins } from "./plugins";
import { framedWorkspace } from "./router";
import { safeMode } from "./safeMode";

let live: Accessor<Takeover> | null = null;

function follow(): Accessor<Takeover> {
  if (live) return live;
  live = createRoot(() => {
    // Off as in safe mode where page code is off (a remote server, a browser tab): no style sheet,
    // module, replacement or placed view is made, whatever a snapshot says is `power`.
    const off = () => safeMode() || !pageCodeAllowed();
    const workspace = createMemo(() => (off() ? null : framedWorkspace()));
    const plugins = usePlugins(workspace);
    const takeover = createMemo(() => computeTakeover(workspace(), plugins().data, off()), NO_TAKEOVER, { equals: sameTakeover });
    // Each new set of conflicts is said once, with the plugins' ids.
    let said = "";
    createEffect(() => {
      const conflicts = takeover().conflicts;
      const line = conflicts.length > 0 ? conflictLine(conflicts) : "";
      if (line !== "" && line !== said) console.warn(line);
      said = line;
    });
    return takeover;
  });
  return live;
}

/** What changes the interface now; reactive. */
export function activeTakeover(): Takeover {
  return follow()();
}

/**
 * Whether any plugin replaces, places, styles or runs anything in the window now: then plugin code
 * shares the window with the shell (the consent layer reads it, with `pageViewsMounted`).
 */
export function takeoverActive(): boolean {
  return anyTakeover(activeTakeover());
}

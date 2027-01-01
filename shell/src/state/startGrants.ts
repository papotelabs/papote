// What the plugins already added ask for beyond their grants when the window connects (a plugin
// read from a local folder may change version between two starts: its new manifest is in force,
// its grant is not). Each `ready` (the first connection, then every reconnection, after which the
// server may run new manifests) reads `plugin.ungranted` for every workspace; what it lists waits
// here for StartGrantsHost to open the new-permissions confirmation (GrantNewDialog) once nothing
// else is in the way. Closing it dismisses what was left ungranted (`plugin.dismissNew`).
//
// An answer is only good for the connection that read it: a newer read, or the person's answer,
// drops it. A failed read asks nothing now and is read again at the next connection; an older
// server without the method answers `-32601`, which asks nothing either.

import type { PluginReloadResult } from "@bindings/PluginReloadResult";
import { createSignal, untrack, type Accessor } from "solid-js";
import { dismissEach, grantKey, newGrantsOfResult, type NewGrant } from "./pluginReload";

/** One answer to show: `id` is new with each answer, so the dialog opens afresh with it. */
export interface StartAsk {
  id: number;
  grants: readonly NewGrant[];
}

export interface StartGrantsDeps {
  /** `plugin.ungranted` for every workspace. */
  read: () => Promise<readonly PluginReloadResult[]>;
  /** `plugin.dismissNew` for one entry, as shown. */
  dismiss: (g: NewGrant) => Promise<void>;
  /** Runs `handler` on each connection that is ready; answers its removal. */
  onReady: (handler: () => void) => () => void;
}

export interface StartGrants {
  /** What the last good answer asks for; null when nothing waits. */
  ask: Accessor<StartAsk | null>;
  /** The confirmation is open with `ask`. */
  showing: Accessor<boolean>;
  /** Opens the confirmation when something waits and it is not open (the host decides when). */
  show: () => void;
  /** The confirmation closed: what is `left` is dismissed; answers once the server was told (a read it dropped then starts again). */
  answered: (left: readonly NewGrant[]) => Promise<void>;
  /** The confirmation's check after a `changed` refusal: what `plugin` asks for now, nothing reloaded. */
  recheck: (plugin: string) => Promise<PluginReloadResult>;
  /** Reads again now, as a connection does. */
  read: () => Promise<void>;
  stop: () => void;
}

/** The same entries, in the same order, asking for the same: a new read of them keeps what the person ticked. */
function sameGrants(a: readonly NewGrant[], b: readonly NewGrant[]): boolean {
  return a.length === b.length && a.every((g, i) => {
    const h = b[i];
    return h !== undefined && grantKey(g) === grantKey(h) && g.version === h.version && JSON.stringify(g.permissions) === JSON.stringify(h.permissions);
  });
}

export function createStartGrants(deps: StartGrantsDeps): StartGrants {
  const [ask, setAsk] = createSignal<StartAsk | null>(null);
  const [showing, setShowing] = createSignal(false);
  let generation = 0;
  let answers = 0;
  /** A read is under way whose answer the person's answer dropped: read again once the server was told. */
  let dropped = false;
  let reading = false;

  const forget = () => {
    setShowing(false);
    setAsk(null);
  };

  const read = async (): Promise<void> => {
    const mine = ++generation;
    // What waits from an earlier connection goes; what is open stays until this answer replaces it.
    if (!showing()) setAsk(null);
    reading = true;
    try {
      const plugins = await deps.read();
      if (mine !== generation) return;
      const grants = plugins.flatMap(newGrantsOfResult);
      if (grants.length === 0) { forget(); return; }
      const now = ask();
      if (showing() && now !== null && sameGrants(now.grants, grants)) return;
      setAsk({ id: ++answers, grants });
    } catch {
      // Not "nothing to ask": nothing is shown from an older answer, and the next connection reads again.
      if (mine === generation) forget();
    } finally {
      if (mine === generation) reading = false;
    }
  };

  // Read when the connection is ready, outside any tracking scope.
  const stopReady = deps.onReady(() => { untrack(() => { void read(); }); });

  return {
    ask,
    showing,
    show: () => { if (ask() !== null && !showing()) setShowing(true); },
    answered: async (left) => {
      if (reading) dropped = true;
      // A read under way was asked before this answer: it could show again what is dismissed now.
      generation++;
      reading = false;
      forget();
      await dismissEach(left, deps.dismiss);
      if (dropped) {
        dropped = false;
        void read();
      }
    },
    recheck: async (plugin) => {
      const found = (await deps.read()).find((r) => r.plugin === plugin);
      return found ?? { plugin, version: "", ungranted: [], heldBack: [] };
    },
    read,
    stop: stopReady,
  };
}

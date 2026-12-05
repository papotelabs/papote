// Reload of a failed plugin, as its Reload buttons do it (the tab's page, the status bar, the
// process line of Settings): restart it, say it is busy meanwhile, and keep why it failed.

import { createSignal, type Accessor } from "solid-js";
import { messageOf } from "../../state/client";
import { restartPlugin } from "../../state/plugins";

export interface PluginReload {
  /** True while the restart is on its way: the button is disabled. */
  busy: Accessor<boolean>;
  /** Why the last restart failed; null before one, or once one succeeds. */
  error: Accessor<string | null>;
  reload: () => Promise<void>;
}

/** Read inside a component: `workspace` and `plugin` are read when Reload is pressed. */
export function createPluginReload(workspace: () => string, plugin: () => string): PluginReload {
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const reload = async () => {
    setBusy(true);
    setError(null);
    try {
      await restartPlugin(workspace(), plugin());
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setBusy(false);
    }
  };
  return { busy, error, reload };
}

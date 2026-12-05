// The shell's one OpenViews (state/openViews.ts), on the connection: views call `viewOpened`
// as they mount; each `hello` (a reconnect) tells the server again.

import { connection } from "./client";
import { createOpenViews } from "./openViews";

const views = createOpenViews({
  opened: (workspace, plugin) => connection.request("plugin.viewOpened", { workspace, plugin }),
  closed: (workspace, plugin) => connection.request("plugin.viewClosed", { workspace, plugin }),
  ready: () => connection.isReady(),
});
connection.onReady(() => { views.reconnected(); });

/** Settles once the server has answered the last `viewOpened` of `plugin` in `workspace` (openViews.ts). */
export function viewsTold(workspace: string, plugin: string): Promise<void> {
  return views.told(workspace, plugin);
}

/** A plugin's view (tab, pane, viewer) mounted in `workspace`; call what it returns when it goes. */
export function viewOpened(workspace: string, plugin: string): () => void {
  return views.open(workspace, plugin);
}

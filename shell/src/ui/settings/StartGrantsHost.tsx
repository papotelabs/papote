// What the plugins already added ask for beyond their grants when the window connects
// (state/startGrants.ts), in the new-permissions confirmation (GrantNewDialog). Mounted once
// (App.tsx). It opens by itself, so only when nothing is in the way: no other dialog open, and not
// on the first-run screen (no workspace yet); once open it stays open until the person closes it.
// Closing it dismisses what was left ungranted; it says that the plugin's page can still grant it.

import { Show, createEffect, onCleanup, untrack } from "solid-js";
import { pluginNameIn } from "../../state/bellLinks";
import { connection, workspaces } from "../../state/client";
import { dismissNewPermissions, readUngranted } from "../../state/pluginNewAsks";
import { createStartGrants } from "../../state/startGrants";
import { createNoDialogOpen } from "../frame/noDialogOpen";
import { GrantNewDialog } from "./GrantNewDialog";

export function StartGrantsHost() {
  const start = createStartGrants({
    read: readUngranted,
    dismiss: (g) => dismissNewPermissions(g.workspace, g.plugin, g.permissions),
    onReady: (handler) => connection.onReady(handler),
  });
  onCleanup(start.stop);
  // Mounted after the first `ready`: that connection is read now.
  if (untrack(connection.status).kind === "ready") void start.read();

  const waiting = () => start.ask() !== null && !start.showing();
  const noDialog = createNoDialogOpen(waiting);
  const pastFirstRun = () => workspaces.status === "ready" && workspaces.list.length > 0;
  createEffect(() => {
    if (waiting() && noDialog() && pastFirstRun()) start.show();
  });

  const nameOf = (plugin: string) => pluginNameIn(workspaces.list, plugin);
  return (
    <Show when={start.showing() ? start.ask() : null} keyed>
      {(ask) => (
        <GrantNewDialog grants={ask.grants} occasion="start" nameOf={nameOf} recheck={start.recheck} onClose={(left) => void start.answered(left)} />
      )}
    </Show>
  );
}

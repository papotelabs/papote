// The shell's one log store, its caps following Settings › General › Logs as they change, its logs
// forgotten when their workspace is deleted or their plugin uninstalled.

import { createEffect, createRoot, on } from "solid-js";
import { connection, workspaces } from "../state/client";
import { logPrefs } from "../state/logPrefs";
import { LogStore } from "./store";

export const logStore = new LogStore(logPrefs);

createRoot(() => {
  createEffect(on(logPrefs, () => { logStore.prefsChanged(); }, { defer: true }));
  // Only a list read whole says a workspace is gone: one still loading, or failed, says nothing.
  createEffect(() => {
    if (workspaces.status !== "ready") return;
    const kept = new Set(workspaces.list.map((w) => w.slug));
    logStore.forget((workspace) => !kept.has(workspace));
  });
});

connection.onPluginInstalledChanged(({ plugin, version }) => {
  if (version === null) logStore.forget((_, p) => p === plugin);
});

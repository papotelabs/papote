// How many times each plugin was read again (`plugin.reloaded`) since the page loaded. What shows
// a plugin's views or its store page tracks it, to load afresh after a Reload. Bumped by
// `pluginReloaded` (state/plugins.ts), once the cached sources and images are forgotten.

import { createStore } from "solid-js/store";

const [reloads, setReloads] = createStore<Record<string, number>>({});

/** Changes each time `plugin` is read again. Read it in a tracking scope. */
export function reloadsOf(plugin: string): number {
  const count = reloads[plugin];
  // Only a number: a plugin named `constructor` would otherwise read Object's own function.
  return typeof count === "number" ? count : 0;
}

export function bumpReload(plugin: string): void {
  setReloads(plugin, reloadsOf(plugin) + 1);
}

// How many times each plugin's installed version changed (`plugin.installedChanged`): an install,
// an Undo or a removal. The store page tracks it beside the reloads, for a plugin that runs
// nowhere (no `plugin.reloaded` follows then).
const [installs, setInstalls] = createStore<Record<string, number>>({});

/** Changes each time `plugin`'s installed version changes. Read it in a tracking scope. */
export function installsOf(plugin: string): number {
  const count = installs[plugin];
  return typeof count === "number" ? count : 0;
}

export function bumpInstall(plugin: string): void {
  setInstalls(plugin, installsOf(plugin) + 1);
}

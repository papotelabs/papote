// What other modules drop when a plugin is removed from a workspace. The editor's document store
// registers here when it loads, so the start-up bundle need not import the editor to clean up after it:
// no store loaded means no document to drop.

type Removal = (workspace: string, plugin: string) => void;

const listeners = new Set<Removal>();

/** Calls `listener` whenever a plugin is removed; returns the function that stops it. */
export function onPluginRemoved(listener: Removal): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Tells every listener that `plugin` was removed from `workspace`. */
export function pluginRemoved(workspace: string, plugin: string): void {
  for (const listener of listeners) listener(workspace, plugin);
}

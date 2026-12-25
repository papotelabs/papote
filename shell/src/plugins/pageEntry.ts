// Where a plugin's view entry runs: in a worker (every view, by default), or in Papote's own window
// as a page view (`"runtime": "page"`), read from the `workspace/<slug>/plugins` snapshot
// (wiki: Plugin sandbox › The page runtime). A page view runs only for a plugin added here whose grant records
// `power`, and never in safe mode, where its place says it is off. Nor where page code is off (a
// browser tab, or the app connected to a remote server: state/pageCode.ts): its place says so. It
// reads that when it answers, so a new caller cannot skip it.

import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { ViewRuntime } from "@bindings/ViewRuntime";
import { pageCodeAllowed } from "../state/pageCode";

/** How a view entry is drawn: `off` is a page view in safe mode, which runs nothing; `blocked` is one where page code is off. */
export type ViewRunner =
  | { kind: "worker" }
  | { kind: "page"; shadow: boolean }
  | { kind: "off" }
  | { kind: "blocked" };

/** What an entry says of where it runs. */
interface RunsAs {
  runtime?: ViewRuntime;
  shadow?: boolean;
}

/** The entry `viewId` of `slot` in a plugin's view; undefined when it has none. */
function entryOf(plugin: PluginView, slot: string, viewId: string): RunsAs | undefined {
  switch (slot) {
    case "shell.tab":
      return plugin.tabs.find((e) => e.id === viewId);
    case "shell.status":
      return plugin.status.find((e) => e.id === viewId);
    case "conversation.card":
      return plugin.cards.find((e) => e.kind === viewId);
    case "shell.pane":
      return plugin.panes.find((e) => e.id === viewId);
    case "shell.viewer":
      return plugin.viewers.find((e) => e.id === viewId);
    default:
      // `shell.widget` and a slot a plugin owns: the views it lends.
      return plugin.slotViews.find((e) => e.slot === slot && e.id === viewId);
  }
}

/**
 * How `plugin`'s view `viewId` in `slot` is drawn. A page entry of a plugin whose grant lacks
 * `power` (the core refuses one, so it should never come) is drawn as a worker view.
 */
export function viewRunnerOf(snapshot: PluginsSnapshot | undefined, plugin: string, slot: string, viewId: string, safe: boolean): ViewRunner {
  if (!snapshot || !Object.hasOwn(snapshot.plugins, plugin)) return { kind: "worker" };
  const view = snapshot.plugins[plugin];
  if (!view || view.added?.power !== true) return { kind: "worker" };
  const entry = entryOf(view, slot, viewId);
  if (entry?.runtime !== "page") return { kind: "worker" };
  if (safe) return { kind: "off" };
  if (!pageCodeAllowed()) return { kind: "blocked" };
  return { kind: "page", shadow: entry.shadow !== false };
}

/** Same runner: a new snapshot that changes nothing for the entry keeps the view running. */
export function sameRunner(a: ViewRunner | null, b: ViewRunner | null): boolean {
  if (a === null || b === null) return a === b;
  return a.kind === b.kind && (a.kind !== "page" || (b.kind === "page" && a.shadow === b.shadow));
}

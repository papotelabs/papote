// Which views run, per workspace and plugin, so a plugin backend's `plugin.event` reaches all of
// its own views there (a tab, a status view, cards), whatever their slot, and no other plugin's
// (wiki: Remote rendering, "Notices: the backend tells a view something"). Nothing is kept for a
// view that starts later: it asks its backend with a call.
// A view event a `ui-log` names in its `feed` is the exception: it goes straight to the shell's log
// store, never to the views, so a run's output skips the worker and keeps filling a hidden log
// (wiki: Log widget, "How lines arrive").

import type { PluginEventParams } from "@bindings/PluginEventParams";

/** What the registry needs of a view: the runtime's `viewEvent` fits. */
export interface ViewEventTarget {
  viewEvent(name: string, data: unknown): void;
}

/** Where a feed view event goes instead of the views: the log store. */
export type FeedSink = (data: unknown) => void;

export class ViewEvents {
  private readonly views = new Map<string, Set<ViewEventTarget>>();
  private readonly feeds = new Map<string, FeedSink>();

  /**
   * Routes the plugin's view event `name` in `workspace` to `sink` from now on, instead of its views
   * (a `ui-log`'s `feed`). The route stays: the log keeps taking output while no node shows it,
   * until the plugin is removed from the workspace ({@link dropFeeds}).
   */
  setFeed(workspace: string, plugin: string, name: string, sink: FeedSink): void {
    this.feeds.set(`${keyOf(workspace, plugin)}\n${name}`, sink);
  }

  /** Drops the plugin's feed routes in `workspace`: it was removed there, and its logs go with it. */
  dropFeeds(workspace: string, plugin: string): void {
    const prefix = `${keyOf(workspace, plugin)}
`;
    for (const key of [...this.feeds.keys()]) if (key.startsWith(prefix)) this.feeds.delete(key);
  }

  /** How many feed routes there are (tests). */
  feedCount(): number {
    return this.feeds.size;
  }

  /** Lists `view` as a running view of `plugin` in `workspace`; call what it returns when it goes. */
  add(workspace: string, plugin: string, view: ViewEventTarget): () => void {
    const key = keyOf(workspace, plugin);
    let set = this.views.get(key);
    if (!set) {
      set = new Set();
      this.views.set(key, set);
    }
    set.add(view);
    const held = set;
    return () => {
      held.delete(view);
      if (held.size === 0 && this.views.get(key) === held) this.views.delete(key);
    };
  }

  /** Hands the event to every listed view of its plugin in its workspace, or to its feed. */
  deliver(event: PluginEventParams): void {
    const feed = this.feeds.get(`${keyOf(event.workspace, event.plugin)}\n${event.name}`);
    if (feed) {
      feed(event.data);
      return;
    }
    const set = this.views.get(keyOf(event.workspace, event.plugin));
    if (!set) return;
    // A copy: a view may go away while it hears the event.
    for (const view of [...set]) view.viewEvent(event.name, event.data);
  }

  /** How many views of the plugin are listed (tests). */
  count(workspace: string, plugin: string): number {
    return this.views.get(keyOf(workspace, plugin))?.size ?? 0;
  }
}

/** Slugs and plugin ids hold no newline, so the pair is unambiguous. */
function keyOf(workspace: string, plugin: string): string {
  return `${workspace}\n${plugin}`;
}

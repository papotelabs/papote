// The feed route of a `ui-log` (wiki: Log widget, "How lines arrive"), set when the node is built,
// while the log widget's chunk (CodeMirror with it) may still be loading. Notices that come before
// the log store is there wait here; the widget's module drains them into it. No CodeMirror here.

import { routeFeed } from "../state/plugins";

/** A notice name a `feed` may give: the handler-like names a backend pushes. */
export const FEED_NAME = /^[A-Za-z][A-Za-z0-9_.-]{0,127}$/;
/** Notices kept while the log store is not loaded; past it the oldest go. */
export const FEED_BUFFER_MAX = 512;

export type LogFeedSink = (workspace: string, plugin: string, data: unknown) => void;

interface Notice {
  workspace: string;
  plugin: string;
  data: unknown;
}

let sink: LogFeedSink | null = null;
let waiting: Notice[] = [];

function take(notice: Notice): void {
  if (sink) {
    sink(notice.workspace, notice.plugin, notice.data);
    return;
  }
  waiting.push(notice);
  if (waiting.length > FEED_BUFFER_MAX) waiting.shift();
}

/** Routes the plugin's view event `name` in `workspace` to the log store, or to the wait until it is there. */
export function routeLogFeed(workspace: string, plugin: string, name: string): void {
  routeFeed(workspace, plugin, name, (data) => { take({ workspace, plugin, data }); });
}

/** Hands every notice that waited, and every later one, to `target`: the log store has loaded. */
export function drainLogFeedTo(target: LogFeedSink): void {
  sink = target;
  const drained = waiting;
  waiting = [];
  for (const notice of drained) take(notice);
}

// "Load older" in the Activity pane: pages of the workspace's log from the store, past the topic's
// live window of the newest 1000 (MVP row 169), through `activity.list` with `before` the oldest
// number known and the pane's filters applied by the server.
//
// What the pane shows is the live window, the entries that left it while older ones are shown
// (else a gap would open between the two as new entries push the oldest out), and the pages
// loaded; merged by `number`, so an entry is never shown twice. Changing the workspace or a
// filter drops the pages: they were filtered for the previous choice.

import type { ActivityEntry } from "@bindings/ActivityEntry";
import type { ActivityListParams } from "@bindings/ActivityListParams";
import type { ActivityListResult } from "@bindings/ActivityListResult";
import { createMemo, createSignal, on, createComputed, type Accessor } from "solid-js";
import type { ActivityFilter } from "./activity";

/** How many entries one "Load older" asks for. */
export const OLDER_PAGE = 200;

/** The `activity.list` params for the page below `before`, with the pane's filters. */
export function olderParams(workspace: string, filter: ActivityFilter, before: number, limit: number): ActivityListParams {
  const params: ActivityListParams = { workspace, before, limit };
  if (filter.plugin !== null) params.plugin = filter.plugin;
  if (filter.outcome !== "all") params.outcome = filter.outcome;
  return params;
}

/** The lowest `number` of the lists, or null when they are all empty. */
export function oldestNumber(...lists: readonly (readonly ActivityEntry[])[]): number | null {
  let min: number | null = null;
  for (const list of lists) for (const e of list) if (min === null || e.number < min) min = e.number;
  return min;
}

/**
 * The lists' entries newest first, each `number` once: the first list's object wins (the live
 * window's, so its row is the one the topic keeps patching).
 */
export function mergeNewestFirst(...lists: readonly (readonly ActivityEntry[])[]): ActivityEntry[] {
  const byNumber = new Map<number, ActivityEntry>();
  for (const list of lists) for (const e of list) if (!byNumber.has(e.number)) byNumber.set(e.number, e);
  return [...byNumber.values()].sort((a, b) => b.number - a.number);
}

export type OlderStatus = "idle" | "loading" | "error";

export interface OlderActivity {
  /** The entries shown besides the live window: those that left it, then the pages, newest first. */
  extra: Accessor<readonly ActivityEntry[]>;
  status: Accessor<OlderStatus>;
  error: Accessor<string | null>;
  /** The last page came back short: the store holds nothing older for these filters. */
  done: Accessor<boolean>;
  /** Asks for the next page; ignored while one is on its way. */
  load: () => void;
}

export interface OlderOptions {
  slug: Accessor<string>;
  filter: Accessor<ActivityFilter>;
  /** The topic's live window, in any order. */
  live: Accessor<readonly ActivityEntry[]>;
  request: (params: ActivityListParams) => Promise<ActivityListResult>;
  messageOf: (error: unknown) => string;
  limit?: number;
}

/** The older pages of one pane; call inside a component (or a root), which owns the signals. */
export function createOlderActivity(options: OlderOptions): OlderActivity {
  const limit = options.limit ?? OLDER_PAGE;
  const [pages, setPages] = createSignal<readonly ActivityEntry[]>([]);
  const [status, setStatus] = createSignal<OlderStatus>("idle");
  const [error, setError] = createSignal<string | null>(null);
  const [done, setDone] = createSignal(false);
  // Bumped on each reset: an answer for an earlier workspace or filter is dropped.
  let generation = 0;

  const filterKey = () => {
    const f = options.filter();
    return `${options.slug()}\u0000${f.plugin ?? ""}\u0000${f.outcome}`;
  };
  createComputed(on(filterKey, () => {
    generation += 1;
    setPages([]);
    setStatus("idle");
    setError(null);
    setDone(false);
  }, { defer: true }));

  const active = () => pages().length > 0 || status() === "loading";

  // Every entry the live window held while older ones are shown: those it has since dropped
  // stay, between the window and the pages. Empty, and not tracked, otherwise.
  const seen = createMemo<ReadonlyMap<number, ActivityEntry>>((prev) => {
    if (!active()) return prev.size === 0 ? prev : new Map();
    let next: Map<number, ActivityEntry> | null = null;
    for (const e of options.live()) {
      if (prev.has(e.number)) continue;
      next ??= new Map(prev);
      next.set(e.number, e);
    }
    return next ?? prev;
  }, new Map());

  const extra = createMemo((): readonly ActivityEntry[] => {
    const p = pages();
    if (p.length === 0) return [];
    return mergeNewestFirst([...seen().values()], p);
  });

  const load = () => {
    if (status() === "loading" || done()) return;
    const before = oldestNumber(options.live(), pages(), [...seen().values()]);
    // An empty log has nothing older.
    if (before === null) {
      setDone(true);
      return;
    }
    const mine = generation;
    setStatus("loading");
    setError(null);
    options.request(olderParams(options.slug(), options.filter(), before, limit)).then(
      (result) => {
        if (mine !== generation) return;
        setPages((prev) => [...prev, ...result.entries]);
        setDone(result.entries.length < limit);
        setStatus("idle");
      },
      (err: unknown) => {
        if (mine !== generation) return;
        setError(options.messageOf(err));
        setStatus("error");
      },
    );
  };

  return { extra, status, error, done, load };
}

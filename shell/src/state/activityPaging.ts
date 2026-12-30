// "Load older" in the Activity pane: pages of the workspace's log from the store, past the topic's
// live window of the newest 1000 (MVP row 169), through `activity.list` with `before` the oldest
// number known and the pane's filters applied by the server.
//
// What the pane shows is the live window, the entries that left it while older ones are shown
// (else a gap would open between the two as new entries push the oldest out), and the pages
// loaded; merged by `number`, so an entry is never shown twice. Changing the workspace or a
// filter drops the pages: they were filtered for the previous choice. The entries kept are copies,
// taken when first seen: a resubscribe reconciles the live window's objects in place, by position.

import type { ActivityEntry } from "@bindings/ActivityEntry";
import type { ActivityListParams } from "@bindings/ActivityListParams";
import type { ActivityListResult } from "@bindings/ActivityListResult";
import { createMemo, createSignal, on, createComputed, untrack, type Accessor } from "solid-js";
import { unwrap } from "solid-js/store";
import { typeInterface, type ActivityFilter } from "./activity";

/** How many entries one "Load older" asks for. */
export const OLDER_PAGE = 200;

/** The `activity.list` params for the page below `before`, with the pane's filters. */
export function olderParams(workspace: string, filter: ActivityFilter, before: number, limit: number): ActivityListParams {
  const params: ActivityListParams = { workspace, before, limit };
  if (filter.plugin !== null) params.plugin = filter.plugin;
  if (filter.outcome !== "all") params.outcome = filter.outcome;
  const interfaceOf = typeInterface(filter.type);
  if (interfaceOf !== null) params.interface = interfaceOf;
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
    return `${options.slug()}\u0000${f.plugin ?? ""}\u0000${f.outcome}\u0000${f.type}`;
  };
  createComputed(on(filterKey, () => {
    generation += 1;
    setPages([]);
    setStatus("idle");
    setError(null);
    setDone(false);
  }, { defer: true }));

  const active = () => pages().length > 0 || status() === "loading";

  // While older entries are shown: a copy of each entry of the live window, by number, and the
  // entries that have left the window since (the gap between it and the pages), appended as they
  // leave. Both are emptied, and nothing is tracked, otherwise. The window's copies are at most
  // its size; the gap holds only what is shown between the window and the pages.
  let held = new Map<number, ActivityEntry>();
  const gap: ActivityEntry[] = [];
  const [gapVersion, setGapVersion] = createSignal(0);
  createComputed(() => {
    if (!active()) {
      held = new Map();
      if (gap.length > 0) {
        gap.length = 0;
        setGapVersion(untrack(gapVersion) + 1);
      }
      return;
    }
    const now = new Set<number>();
    for (const e of options.live()) {
      now.add(e.number);
      if (!held.has(e.number)) held.set(e.number, structuredClone(unwrap(e)));
    }
    let left = false;
    for (const [number, e] of held) {
      if (now.has(number)) continue;
      held.delete(number);
      gap.push(e);
      left = true;
    }
    if (left) setGapVersion(untrack(gapVersion) + 1);
  });

  const extra = createMemo((): readonly ActivityEntry[] => {
    gapVersion();
    const p = pages();
    if (p.length === 0) return [];
    return mergeNewestFirst(gap, p);
  });

  const load = () => {
    if (status() === "loading" || done()) return;
    const before = oldestNumber(options.live(), pages(), gap);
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

// The background tray's store: the topic `background` (every activity running now, of every
// workspace and of none) as the status bar shows it. Null slots are dropped, the list is in the
// order the activities began, and a workspace sees its own and those tied to none. An activity
// shows only SHOW_AFTER_MS after it began, so a brief one (a warm compile, a quick plugin start)
// never flickers the icon. The words read aloud for a change of count come from here too, paced
// so a burst of begins and ends is said once.

import type { BackgroundActivity } from "@bindings/BackgroundActivity";
import type { BackgroundSnapshot } from "@bindings/BackgroundSnapshot";
import type { BackgroundSource } from "@bindings/BackgroundSource";
import { createEffect, createMemo, createSignal, on, onCleanup, untrack, type Accessor } from "solid-js";
import { BACKGROUND_TOPIC } from "../api/backgroundWire";
import type { TopicState } from "../api/topics";
import { bg, bgAround, bgCount } from "./backgroundStrings";
import { useTopic } from "./client";
import { compareText } from "./compare";
import { elapsedText } from "./turnStrings";

/** An activity shows this long after it began. */
export const SHOW_AFTER_MS = 400;
/** A change of the count is read aloud once it has held this long. */
export const ANNOUNCE_AFTER_MS = 1000;

type Slots = readonly (BackgroundActivity | null)[];

/** The timers and the clock, for tests to drive. */
export interface TrayDeps {
  now?: () => number;
  setTimer?: (fn: () => void, ms: number) => unknown;
  clearTimer?: (handle: unknown) => void;
}

/** `deps`, the browser's clock and timers where it gives none. */
export function depsOf(deps: TrayDeps = {}): Required<TrayDeps> {
  return {
    now: () => Date.now(),
    setTimer: (fn, ms) => setTimeout(fn, ms),
    clearTimer: (handle) => { clearTimeout(handle as ReturnType<typeof setTimeout>); },
    ...deps,
  };
}

/** The activities of `slots`, the ended ones' empty slots dropped, in the order they began. */
export function runningOf(slots: Slots | undefined): BackgroundActivity[] {
  const running = (slots ?? []).filter((a): a is BackgroundActivity => a !== null);
  return running.sort((a, b) => a.startedAt - b.startedAt || compareText(a.id, b.id));
}

/** Whether `workspace` shows the activity: its own, and those tied to no workspace. */
export function showsIn(activity: BackgroundActivity, workspace: string | null): boolean {
  return activity.workspace === null || activity.workspace === workspace;
}

/**
 * How long, from `now`, before an activity begun at `startedAt` shows. The start is the server's
 * clock: one that reads ahead or behind this one moves the wait by SHOW_AFTER_MS at most.
 */
export function showDelay(startedAt: number, now: number): number {
  return Math.min(SHOW_AFTER_MS, Math.max(0, SHOW_AFTER_MS - (now - startedAt)));
}

/**
 * The ids of the activities of `running` old enough to show. One that ends before its time never
 * shows; a change to one (its label, its progress) does not start its wait again.
 */
export function createShownIds(running: Accessor<readonly BackgroundActivity[]>, deps: TrayDeps = {}): Accessor<ReadonlySet<string>> {
  const { now, setTimer, clearTimer } = depsOf(deps);
  const shown = new Set<string>();
  const waiting = new Map<string, unknown>();
  const [ids, setIds] = createSignal<ReadonlySet<string>>(new Set());
  const publish = () => setIds(new Set(shown));
  createEffect(() => {
    const starts = running().map((a) => [a.id, a.startedAt] as const);
    untrack(() => {
      const here = new Set(starts.map(([id]) => id));
      let changed = false;
      for (const id of [...shown]) {
        if (!here.has(id)) changed = shown.delete(id) || changed;
      }
      for (const [id, timer] of [...waiting]) {
        if (here.has(id)) continue;
        clearTimer(timer);
        waiting.delete(id);
      }
      for (const [id, startedAt] of starts) {
        if (shown.has(id) || waiting.has(id)) continue;
        const wait = showDelay(startedAt, now());
        if (wait <= 0) {
          shown.add(id);
          changed = true;
          continue;
        }
        waiting.set(id, setTimer(() => {
          waiting.delete(id);
          shown.add(id);
          publish();
        }, wait));
      }
      if (changed) publish();
    });
  });
  onCleanup(() => {
    for (const timer of waiting.values()) clearTimer(timer);
    waiting.clear();
  });
  return ids;
}

/** What the tray draws, for one workspace. */
export interface BackgroundTrayState {
  /** The activities to show, in the order they began. */
  activities: Accessor<BackgroundActivity[]>;
  /** Why the list could not be read; null when it could. */
  error: Accessor<string | null>;
}

/** The tray's state from the topic's slots, for `workspace`. */
export function createTray(topic: Accessor<Pick<TopicState<BackgroundSnapshot>, "data" | "status" | "error">>, workspace: Accessor<string | null>, deps: TrayDeps = {}): BackgroundTrayState {
  const running = createMemo(() => runningOf(topic().data?.slots));
  const shown = createShownIds(running, deps);
  const activities = createMemo(() => {
    const ids = shown();
    const here = workspace();
    return running().filter((a) => ids.has(a.id) && showsIn(a, here));
  });
  const error = () => (topic().status === "error" ? (topic().error ?? "") : null);
  return { activities, error };
}

/** The tray's state while the calling component lives: it holds the topic `background`. */
export function useBackgroundTray(workspace: Accessor<string | null>, deps: TrayDeps = {}): BackgroundTrayState {
  return createTray(useTopic<BackgroundSnapshot>(() => BACKGROUND_TOPIC), workspace, deps);
}

/**
 * What shows beside the tray's icon: the one activity's own label, or how many run ("3 background
 * tasks"); null while nothing runs.
 */
export function trayText(activities: readonly Pick<BackgroundActivity, "label">[]): string | null {
  const [only, more] = activities;
  if (only === undefined) return null;
  return more === undefined ? only.label : bgCount("tray.short", activities.length);
}

/**
 * The button's accessible name: "2 background tasks running", "No background tasks". It holds what
 * shows beside the icon (`trayText`), so one alone is named by its label first.
 */
export function trayLabel(activities: readonly Pick<BackgroundActivity, "label">[]): string {
  const [only, more] = activities;
  if (only === undefined) return bg("tray.idle");
  return more === undefined ? bg("tray.running.only", { label: only.label }) : bgCount("tray.running", activities.length);
}

/**
 * What a screen reader is told when the count of shown activities changes: said once the count
 * has held ANNOUNCE_AFTER_MS, and only when it differs from the last one said, so a burst is one
 * sentence and one that comes and goes meanwhile is none. The count at the start is not news.
 */
export function createAnnouncement(count: Accessor<number>, deps: TrayDeps = {}): Accessor<string> {
  const { setTimer, clearTimer } = depsOf(deps);
  const [text, setText] = createSignal("");
  let said = untrack(count);
  let timer: unknown = null;
  const stop = () => {
    if (timer !== null) clearTimer(timer);
    timer = null;
  };
  createEffect(on(count, (n) => {
    stop();
    if (n === said) return;
    timer = setTimer(() => {
      timer = null;
      said = n;
      setText(n === 0 ? bg("tray.finished") : bgCount("tray.running", n));
    }, ANNOUNCE_AFTER_MS);
  }, { defer: true }));
  onCleanup(stop);
  return text;
}

/** Who declared an activity, for the person: Papote, or the plugin by the name `pluginName` gives (its id without one). */
export function sourceName(source: BackgroundSource, pluginName: (id: string) => string | undefined): string {
  return source.kind === "papote" ? bg("row.papote") : (pluginName(source.plugin) ?? source.plugin);
}

/** How far an activity is, for its bar: whole percents of its `progress`; null without one. */
export function percentOf(activity: Pick<BackgroundActivity, "progress">): number | null {
  const p = activity.progress;
  return typeof p === "number" && Number.isFinite(p) ? Math.round(Math.min(1, Math.max(0, p)) * 100) : null;
}

/**
 * The line under an activity's label at `now`, cut around who declared it (drawn there in its own
 * colour): how long it has run, then what is left when it gave an estimate ("about 40 sec left"),
 * or that it runs late.
 */
export function metaAround(activity: Pick<BackgroundActivity, "startedAt" | "expectedEndAt">, now: number): [string, string] {
  const elapsed = elapsedText(now - activity.startedAt);
  const end = activity.expectedEndAt;
  if (end === undefined) return bgAround("row.meta", "source", { elapsed });
  const left = end - now;
  if (left <= 0) return bgAround("row.metaLate", "source", { elapsed });
  // Whole seconds, rounded up: "1 sec" to the end, never "0 sec left".
  return bgAround("row.metaLeft", "source", { elapsed, left: elapsedText(left + 999) });
}

// What the person set in a log (wiki: Log widget): the filter, find, wrap, timestamps and whether
// it follows its end, kept per log (editor/keptWidget.ts's id) past a reload. The log store keeps
// them in memory for a tab switch (store.ts's `ui`); this writes them to the kept store each time
// they change, and gives them back to a log no node has drawn since the page loaded. A value the
// view gives as an explicit prop (`wrap`, `timestamps`, `follow`) wins over the kept one. Typed
// text (the filter, find's query): a draft, written 300 ms after the last change.

import type { LogLevel, LogMatchOptions, LogTimestamps } from "@papote/plugin";
import { keptStore } from "../state/kept";
import { LEVELS, type FilterState } from "./filter";
import type { FindState } from "./finder";
import type { LogEntry, LogUi } from "./store";

/** What is kept of a log. */
export interface KeptLog {
  wrap: boolean;
  timestamps: LogTimestamps;
  find: FindState;
  filter: FilterState;
  follow: boolean;
}

/** The longest filter or find text kept. */
const MAX_TEXT = 2000;

const bool = (v: unknown): v is boolean => typeof v === "boolean";
const text = (v: unknown): v is string => typeof v === "string" && v.length <= MAX_TEXT;
const record = (v: unknown): Record<string, unknown> | null => (typeof v === "object" && v !== null && !Array.isArray(v) ? (v as Record<string, unknown>) : null);

function optionsOf(value: unknown): LogMatchOptions | undefined {
  const o = record(value);
  if (!o || !bool(o.caseSensitive) || !bool(o.wholeWord) || !bool(o.regexp)) return undefined;
  return { caseSensitive: o.caseSensitive, wholeWord: o.wholeWord, regexp: o.regexp };
}

/** A kept log, checked: undefined for anything else. */
export function readLog(value: unknown): KeptLog | undefined {
  const v = record(value);
  if (!v || !bool(v.wrap) || !bool(v.follow) || (v.timestamps !== "off" && v.timestamps !== "time" && v.timestamps !== "elapsed")) return undefined;
  const find = record(v.find);
  const filter = record(v.filter);
  const findOptions = optionsOf(find?.options);
  const filterOptions = optionsOf(filter?.options);
  if (!find || !filter || !findOptions || !filterOptions || !bool(find.open) || !text(find.query) || !text(filter.text)) return undefined;
  const levels = Array.isArray(filter.levels) ? filter.levels : null;
  if (!levels?.every((l) => (LEVELS as readonly unknown[]).includes(l))) return undefined;
  return {
    wrap: v.wrap,
    timestamps: v.timestamps,
    follow: v.follow,
    find: { open: find.open, query: find.query, options: findOptions },
    filter: { text: filter.text, options: filterOptions, levels: [...new Set(levels as LogLevel[])] },
  };
}

const keptLog = keptStore<KeptLog | null>("log.ui", null, readLog, { scope: "workspace", max: 200, draft: true });

/** The view's explicit props: those it left out are undefined. */
export interface LogProps {
  wrap?: boolean;
  timestamps?: LogTimestamps;
}

/**
 * Gives a log no node drew since the page loaded (`entry.ui` null) the choices kept for `id`, the
 * view's explicit props first; answers the kept `follow` (undefined when nothing is kept).
 */
export function seedLog(entry: LogEntry, id: string, props: LogProps): boolean | undefined {
  const kept = keptLog.get(id);
  if (!kept) return undefined;
  if (entry.ui === null) {
    entry.ui = { wrap: props.wrap ?? kept.wrap, timestamps: props.timestamps ?? kept.timestamps, find: kept.find, filter: kept.filter };
    // The filter's index follows the state given (the model builds find's).
    if (kept.filter.text !== "" || kept.filter.levels.length > 0) entry.filter.set(kept.filter);
  }
  return kept.follow;
}

/** Keeps a log's choices as they are now; all at their defaults, nothing is kept. */
export function keepLog(id: string, ui: LogUi | null, follow: boolean): void {
  if (!ui) return;
  const idle = !ui.find.open && ui.find.query === "" && ui.filter.text === "" && ui.filter.levels.length === 0;
  if (idle && !ui.wrap && ui.timestamps === "off" && follow) {
    keptLog.forget(id);
    return;
  }
  keptLog.set(id, {
    wrap: ui.wrap,
    timestamps: ui.timestamps,
    follow,
    find: { open: ui.find.open, query: ui.find.query, options: { ...ui.find.options } },
    filter: { text: ui.filter.text, options: { ...ui.filter.options }, levels: [...ui.filter.levels] },
  });
}

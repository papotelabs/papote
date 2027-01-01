// The person's choices for one log (wiki: Log widget, "The shape": find and filter state, wrap,
// timestamps are the widget's, kept in the store): signals over the entry's `ui`, written back on
// each change so a tab switched away and back finds them, and the events a change sends the view
// (`options` for the person's toggles, `find` throttled 250 ms, `filter` once the shown lines are
// counted). The view's props and commands set them too ("the view may set them").

import type { LogLevel, LogMatchOptions, LogTimestamps } from "@papote/plugin";
import { createSignal, onCleanup, untrack } from "solid-js";
import { throttle } from "../editor/throttle";
import type { FilterState } from "./filter";
import type { FindState } from "./finder";
import { initialUi, type LogEntry, type LogUi } from "./store";

export type By = "person" | "view";

export interface LogModel {
  wrap: () => boolean;
  timestamps: () => LogTimestamps;
  find: () => FindState;
  filter: () => FilterState;
  setWrap: (on: boolean, by: By) => void;
  setTimestamps: (value: LogTimestamps, by: By) => void;
  /** Opens the bar (with a query and options when given). */
  openFind: (query?: string, options?: Partial<LogMatchOptions>) => void;
  closeFind: () => void;
  setFindQuery: (query: string) => void;
  toggleFindOption: (key: keyof LogMatchOptions) => void;
  /** What is given replaces, the rest stays. */
  setFilter: (next: { text?: string; options?: Partial<LogMatchOptions>; levels?: readonly LogLevel[] }) => void;
  /** The shown lines were counted after a filter change: sends `filter` (once per change). */
  filterCounted: (shown: number, held: number) => boolean;
  /** Find's count changed: sends `find` (throttled). */
  findCounted: (count: number | undefined) => void;
}

export interface ModelInit {
  entry: LogEntry;
  wrap: boolean;
  timestamps: LogTimestamps;
  lineNumbers: () => boolean;
  emit: (name: string, payload: unknown) => void;
}

export function createLogModel(init: ModelInit): LogModel {
  const entry = init.entry;
  const ui: LogUi = entry.ui ?? (entry.ui = initialUi(init.wrap, init.timestamps));
  const [wrap, setWrapSig] = createSignal(ui.wrap);
  const [timestamps, setTimesSig] = createSignal(ui.timestamps);
  const [find, setFindSig] = createSignal<FindState>(ui.find);
  const [filter, setFilterSig] = createSignal<FilterState>(ui.filter);
  // The indexes follow the state kept (a node drawn again finds them built).
  if (entry.finder.active !== (ui.find.open && ui.find.query !== "")) entry.finder.set(ui.find.open ? ui.find.query : "", ui.find.options);
  let filterPending = false;
  let lastFindCount: number | undefined;

  const options = () => {
    init.emit("options", { wrap: wrap(), timestamps: timestamps(), lineNumbers: untrack(init.lineNumbers) });
  };
  const sendFind = throttle(() => { untrack(() => {
    const f = find();
    const payload: Record<string, unknown> = { query: f.query, options: { ...f.options }, open: f.open };
    if (lastFindCount !== undefined) payload.count = lastFindCount;
    init.emit("find", payload);
  }); }, 250, true);
  onCleanup(() => { sendFind.cancel(); });

  const putFind = (next: FindState) => {
    ui.find = next;
    entry.keep?.();
    setFindSig(next);
    entry.finder.set(next.open ? next.query : "", next.options);
    lastFindCount = undefined;
    sendFind(undefined);
  };
  const putFilter = (next: FilterState) => {
    ui.filter = next;
    entry.keep?.();
    setFilterSig(next);
    entry.filter.set(next);
    entry.finder.restart();
    filterPending = true;
  };

  return {
    wrap,
    timestamps,
    find,
    filter,
    setWrap(on, by) {
      if (wrap() === on) return;
      ui.wrap = on;
      entry.keep?.();
      setWrapSig(on);
      if (by === "person") options();
    },
    setTimestamps(value, by) {
      if (timestamps() === value) return;
      ui.timestamps = value;
      entry.keep?.();
      setTimesSig(value);
      if (by === "person") options();
    },
    openFind(query, opts) {
      const f = find();
      putFind({ open: true, query: query ?? f.query, options: { ...f.options, ...opts } });
    },
    closeFind() {
      if (!find().open) return;
      putFind({ ...find(), open: false });
    },
    setFindQuery(query) {
      putFind({ ...find(), query });
    },
    toggleFindOption(key) {
      const f = find();
      putFind({ ...f, options: { ...f.options, [key]: !f.options[key] } });
    },
    setFilter(next) {
      const f = filter();
      putFilter({ text: next.text ?? f.text, options: { ...f.options, ...next.options }, levels: [...(next.levels ?? f.levels)] });
    },
    filterCounted(shown, held) {
      if (!filterPending) return false;
      filterPending = false;
      const f = filter();
      init.emit("filter", { text: f.text, options: { ...f.options }, levels: [...f.levels], shown, held });
      return true;
    },
    findCounted(count) {
      if (!find().open || find().query === "" || count === lastFindCount) return;
      lastFindCount = count;
      sendFind(undefined);
    },
  };
}

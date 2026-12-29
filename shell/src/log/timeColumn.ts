// The time column of a log (wiki: Log widget, "Timestamps"): the time of day as the rest of Papote
// writes it, in the locale's habit (`5:13:29 PM`, `17:13:29`; the full date and time as the cell's
// title), or the time since the first held line (`+1.2 s`). A line without `ts` has none. What a
// copy takes adds it when it is shown.

import type { LogTimestamps } from "@papote/plugin";
import { createMemo, type Accessor } from "solid-js";
import { formatTimeSeconds } from "../state/format";
import type { HeldLine, LogBuffer } from "./buffer";

export interface TimeColumn {
  timeOf: (line: HeldLine) => { text: string; title: string } | null;
  /** What a copied line starts with: its time and a space, when the column is shown. */
  prefix: (line: HeldLine) => string;
  /** The cell's inline size for the time of day (room for its widest time); undefined in the other modes. */
  width: Accessor<string | undefined>;
}

/**
 * The most characters a time of day takes in `locale` (`12:59:59 PM`: 11 in English, `23:59:59`:
 * 8 in British English), every hour tried, for the column's width and the padding that keeps the
 * lines' text in line whatever the hour's digits.
 */
export function widestTime(locale: string): number {
  let widest = 0;
  for (let hour = 0; hour < 24; hour += 1) {
    widest = Math.max(widest, formatTimeSeconds(new Date(2000, 0, 1, hour, 59, 59).getTime(), locale).length);
  }
  return widest;
}

export function createTimeColumn(o: {
  buffer: () => LogBuffer;
  tick: Accessor<number>;
  first: Accessor<number>;
  total: Accessor<number>;
  timestamps: Accessor<LogTimestamps>;
  locale: Accessor<string>;
}): TimeColumn {
  const widest = createMemo(() => widestTime(o.locale()));
  const full = createMemo(() => new Intl.DateTimeFormat(o.locale(), { dateStyle: "medium", timeStyle: "medium" }));
  const seconds = createMemo(() => new Intl.NumberFormat(o.locale(), { style: "unit", unit: "second", maximumFractionDigits: 1, signDisplay: "always" }));
  const firstTs = createMemo(() => {
    o.tick();
    const b = o.buffer();
    for (let n = o.first(); n <= Math.min(o.total(), o.first() + 200); n += 1) {
      const ts = b.line(n)?.ts;
      if (ts !== undefined) return ts;
    }
    return undefined;
  });
  const timeOf = (line: HeldLine) => {
    if (line.ts === undefined) return null;
    const title = full().format(line.ts);
    if (o.timestamps() === "elapsed") {
      const from = firstTs();
      return { text: from === undefined ? "" : seconds().format((line.ts - from) / 1000), title };
    }
    // Padded at the start to the widest time: `9:46:08 PM` lines up with `12:13:29 PM`, on screen and copied.
    return { text: formatTimeSeconds(line.ts, o.locale()).padStart(widest()), title };
  };
  return {
    timeOf,
    prefix(line) {
      const time = o.timestamps() === "off" ? null : timeOf(line);
      return time ? `${time.text} ` : "";
    },
    // As wide as the elapsed column (5.6rem) at least, wider when the locale's times need it (+ the cell's end padding).
    width: () => (o.timestamps() === "time" ? `max(5.6rem, calc(${String(widest())}ch + 0.7rem))` : undefined),
  };
}

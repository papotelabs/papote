// The time column of a log (wiki: Log widget, "Timestamps"): the locale's time of day (`HH:mm:ss`,
// the full date and time as the cell's title), or the time since the first held line (`+1.2 s`).
// A line without `ts` has none. What a copy takes adds it when it is shown.

import type { LogTimestamps } from "@papote/plugin";
import { createMemo, type Accessor } from "solid-js";
import type { HeldLine, LogBuffer } from "./buffer";
import { clockFormat } from "./follow";

export interface TimeColumn {
  timeOf: (line: HeldLine) => { text: string; title: string } | null;
  /** What a copied line starts with: its time and a space, when the column is shown. */
  prefix: (line: HeldLine) => string;
}

export function createTimeColumn(o: {
  buffer: () => LogBuffer;
  tick: Accessor<number>;
  first: Accessor<number>;
  total: Accessor<number>;
  timestamps: Accessor<LogTimestamps>;
  locale: Accessor<string>;
}): TimeColumn {
  const clock = createMemo(() => clockFormat(o.locale()));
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
    return { text: clock().format(line.ts), title };
  };
  return {
    timeOf,
    prefix(line) {
      const time = o.timestamps() === "off" ? null : timeOf(line);
      return time ? `${time.text} ` : "";
    },
  };
}

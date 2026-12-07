// Numbers, sizes, percents, durations and times in the view's locale, all through `Intl` (wiki: UI
// component guidelines › Text: i18n). `formats(locale)` is made once per locale and reused.
//
// Sizes, durations and moments are the SDK's (`formats` of `@papote/plugin/view`; its header says
// the conventions); this adds the numbers and percents only the monitor draws, and takes times as
// Unix seconds, as the backend sends them. Percents are CPU-style values (22.4 means 22.4%).

import { formats as sdkFormats, supported } from "@papote/plugin/view";

export { byteUnit } from "@papote/plugin/view";

export interface Formats {
  readonly locale: string;
  /** A plain number: `1,234`. */
  number(n: number): string;
  /** A number with at most `digits` decimals: `3.6`. */
  decimal(n: number, digits?: number): string;
  /** A size: `3.8 GB`, `596 MB`, `0 B`. */
  bytes(n: number): string;
  /** A size change, signed: `+412 MB`, `−1.2 GB`, `0 B`. */
  bytesChange(n: number): string;
  /** A percent value (22.4 → `22%`; under 10, one decimal: `4.5%`). */
  percent(value: number): string;
  /** A duration in seconds, its two or three largest parts: `3 days 4 hr 12 min`, `45 sec`. */
  duration(seconds: number): string;
  /** A time of day with seconds: `14:55:08`. */
  clock(unix: number): string;
  /** A time of day: `14:49`. */
  time(unix: number): string;
  /** A moment (Unix seconds): the time today, the weekday and time within the week, else the date and time. */
  when(unix: number, now: number): string;
}

export function formats(locale: string): Formats {
  const loc = supported(locale);
  const sdk = sdkFormats(loc);
  const plain = new Intl.NumberFormat(loc, { maximumFractionDigits: 0 });
  const decimals = new Map<number, Intl.NumberFormat>();
  const decimalOf = (digits: number) => {
    let f = decimals.get(digits);
    if (!f) {
      f = new Intl.NumberFormat(loc, { maximumFractionDigits: digits });
      decimals.set(digits, f);
    }
    return f;
  };
  const pct0 = new Intl.NumberFormat(loc, { style: "percent", maximumFractionDigits: 0 });
  const pct1 = new Intl.NumberFormat(loc, { style: "percent", maximumFractionDigits: 1 });
  return {
    locale: loc,
    number: (n) => plain.format(n),
    decimal: (n, digits = 1) => decimalOf(digits).format(n),
    bytes: (n) => sdk.bytes(n),
    bytesChange: (n) => sdk.bytesChange(n),
    percent: (v) => (Math.abs(v) < 10 && v !== 0 ? pct1 : pct0).format(v / 100),
    duration: (seconds) => sdk.duration(seconds * 1000),
    clock: (unix) => sdk.clock(unix * 1000),
    time: (unix) => sdk.time(unix * 1000),
    when: (unix, now) => sdk.when(unix * 1000, now * 1000),
  };
}

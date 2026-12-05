// Numbers, sizes, percents, durations and times in the view's locale, all through `Intl` (wiki: UI
// component guidelines › Text: i18n). `formats(locale)` is made once per locale and reused.
//
// Sizes are binary (1 GB = 1024³ bytes, as Windows and the mockup count: a 32 GiB computer reads
// "32 GB"), named with `Intl`'s byte units, three significant digits ("1.24 GB", "596 MB").
// Percents are CPU-style values (22.4 means 22.4%). Times are Unix seconds.

import { supported } from "./i18n.ts";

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
  /** A day and time, the weekday within the week: `Mon 10:43`, else `3 Nov 2026, 10:43`. */
  when(unix: number, now: number): string;
}

const UNITS = ["byte", "kilobyte", "megabyte", "gigabyte", "terabyte", "petabyte"] as const;

/** The unit index and the value in it of `bytes` (binary steps). */
export function byteUnit(bytes: number): { unit: (typeof UNITS)[number]; value: number } {
  let value = Math.abs(bytes);
  let i = 0;
  while (value >= 1024 && i < UNITS.length - 1) {
    value /= 1024;
    i += 1;
  }
  return { unit: UNITS[i] ?? "byte", value: bytes < 0 ? -value : value };
}

export function formats(locale: string): Formats {
  const loc = supported(locale);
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
  const sizeFormats = new Map<string, Intl.NumberFormat>();
  const sizeOf = (unit: string, signed: boolean) => {
    const key = `${unit}:${String(signed)}`;
    let f = sizeFormats.get(key);
    if (!f) {
      const options = { maximumSignificantDigits: 3, signDisplay: signed ? "exceptZero" : "auto" } as const;
      // `Intl`'s short "byte" spells out in English ("0 byte"): a plain number, "B" added by `size`.
      f = unit === "byte" ? new Intl.NumberFormat(loc, options) : new Intl.NumberFormat(loc, { ...options, style: "unit", unit, unitDisplay: "short" });
      sizeFormats.set(key, f);
    }
    return f;
  };
  const pct0 = new Intl.NumberFormat(loc, { style: "percent", maximumFractionDigits: 0 });
  const pct1 = new Intl.NumberFormat(loc, { style: "percent", maximumFractionDigits: 1 });
  const parts = (["day", "hour", "minute", "second"] as const).map((unit) => new Intl.NumberFormat(loc, { style: "unit", unit, unitDisplay: "short" }));
  const list = new Intl.ListFormat(loc, { type: "unit", style: "narrow" });
  const clock = new Intl.DateTimeFormat(loc, { hour: "2-digit", minute: "2-digit", second: "2-digit" });
  const time = new Intl.DateTimeFormat(loc, { hour: "2-digit", minute: "2-digit" });
  const weekday = new Intl.DateTimeFormat(loc, { weekday: "short", hour: "2-digit", minute: "2-digit" });
  const date = new Intl.DateTimeFormat(loc, { dateStyle: "medium", timeStyle: "short" });
  const size = (n: number, signed: boolean) => {
    if (!Number.isFinite(n)) return `${sizeOf("byte", false).format(0)} B`;
    const { unit, value } = byteUnit(n);
    const text = sizeOf(unit, signed).format(value);
    return unit === "byte" ? `${text} B` : text;
  };
  return {
    locale: loc,
    number: (n) => plain.format(n),
    decimal: (n, digits = 1) => decimalOf(digits).format(n),
    bytes: (n) => size(n, false),
    bytesChange: (n) => size(n, true),
    percent: (v) => (Math.abs(v) < 10 && v !== 0 ? pct1 : pct0).format(v / 100),
    duration: (seconds) => {
      const s = Math.max(0, Math.floor(seconds));
      const amounts = [Math.floor(s / 86400), Math.floor((s % 86400) / 3600), Math.floor((s % 3600) / 60), s % 60];
      const first = amounts.findIndex((a) => a > 0);
      if (first === -1) return parts[3]?.format(0) ?? "0";
      // Days and hours go down to minutes; minutes show seconds only under 10 min.
      const last = first <= 1 || s >= 600 ? 2 : 3;
      const shown: string[] = [];
      for (let i = first; i <= last; i += 1) {
        const a = amounts[i] ?? 0;
        if (a > 0) shown.push(parts[i]?.format(a) ?? String(a));
      }
      return list.format(shown);
    },
    clock: (unix) => clock.format(unix * 1000),
    time: (unix) => time.format(unix * 1000),
    when: (unix, now) => (now - unix < 6 * 86400 ? weekday : date).format(unix * 1000),
  };
}

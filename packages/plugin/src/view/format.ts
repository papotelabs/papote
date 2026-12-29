// The one set of formatters for sizes, durations, ages and moments, all through `Intl` in the
// view's locale. Conventions (every plugin uses these, none keeps its own):
//
// - Bytes are binary (1 KB = 1024 bytes, as Windows counts), named with `Intl`'s short byte units
//   ("kB" written "KB", `sizeText`) and three significant digits: `596 MB`, `1.24 GB`, `0 B`.
// - A duration is in milliseconds and shows its two largest parts (three under ten minutes): `3 days 4 hr`,
//   `12 min`, `1 min 5 sec`, `45 sec`.
// - An age ("ago") is in the largest whole unit from a minute up (minute, hour, day, week, month, year),
//   short style, `numeric: "auto"`; under a minute it is the `justNow` text the caller passes (its
//   catalogue's words), else `Intl`'s "now".
// - A moment ("when"): the time alone on the same day, the weekday and time within the last 6 days,
//   else the medium date and time.
// Times are Unix milliseconds.

import { supported } from "./i18n.js";

/** The formatters of one locale; made once per locale with {@link formats}. */
export interface Formats {
  readonly locale: string;
  /** A size: `3.8 GB`, `596 MB`, `0 B`. */
  bytes(n: number): string;
  /** A size change, signed: `+412 MB`, `-1.2 GB`, `0 B`. */
  bytesChange(n: number): string;
  /** A length of time in milliseconds, its two or three largest parts: `3 days 4 hr`, `45 sec`. */
  duration(ms: number): string;
  /** How long ago `ms` was, seen at `now`: `12 min. ago`; `justNow` (default `now`) under a minute; a time ahead of `now` reads as `justNow`. */
  ago(ms: number, now: number, justNow?: string): string;
  /** A moment, as the conventions above; `now` decides what counts as today and this week. */
  when(ms: number, now: number): string;
  /** A time of day: `14:49`. */
  time(ms: number): string;
  /** A time of day with seconds: `14:55:08`. */
  clock(ms: number): string;
}

const BYTE_UNITS = ["byte", "kilobyte", "megabyte", "gigabyte", "terabyte", "petabyte"] as const;
const DAY = 86_400_000;

/**
 * `value` written by `format` (a `style: "unit"` byte format), with `Intl`'s "kB" as "KB", as
 * Settings writes it and Windows counts (1 KB = 1024 bytes); the other units, the spaces and the
 * sign as `Intl` wrote them. For every size the shell and the views print.
 */
export function sizeText(format: Intl.NumberFormat, value: number): string {
  return format.formatToParts(value).map((p) => (p.type === "unit" && p.value === "kB" ? "KB" : p.value)).join("");
}

/** The unit and the value in it of `bytes`, by binary steps. */
export function byteUnit(bytes: number): { unit: (typeof BYTE_UNITS)[number]; value: number } {
  let value = Math.abs(bytes);
  let i = 0;
  while (value >= 1024 && i < BYTE_UNITS.length - 1) {
    value /= 1024;
    i += 1;
  }
  return { unit: BYTE_UNITS[i] ?? "byte", value: bytes < 0 ? -value : value };
}

function sameDay(a: number, b: number): boolean {
  const x = new Date(a);
  const y = new Date(b);
  return x.getFullYear() === y.getFullYear() && x.getMonth() === y.getMonth() && x.getDate() === y.getDate();
}

const AGE_STEPS: readonly (readonly [number, Intl.RelativeTimeFormatUnit])[] = [
  [60, "minute"],
  [3600, "hour"],
  [86_400, "day"],
  [604_800, "week"],
  [2_629_800, "month"],
  [31_557_600, "year"],
];

/** Formatters for `locale` (one `Intl` does not know becomes `en`). */
export function formats(locale: string): Formats {
  const loc = supported(locale);
  const sizes = new Map<string, Intl.NumberFormat>();
  const sizeOf = (unit: string, signed: boolean) => {
    const key = `${unit}:${String(signed)}`;
    let f = sizes.get(key);
    if (!f) {
      const options = { maximumSignificantDigits: 3, signDisplay: signed ? "exceptZero" : "auto" } as const;
      // `Intl`'s short "byte" spells out in English ("0 byte"): a plain number, "B" added by `size`.
      f = unit === "byte" ? new Intl.NumberFormat(loc, options) : new Intl.NumberFormat(loc, { ...options, style: "unit", unit, unitDisplay: "short" });
      sizes.set(key, f);
    }
    return f;
  };
  const size = (n: number, signed: boolean) => {
    // A no-break space, as `Intl` writes the other units' spaces.
    const nbsp = String.fromCodePoint(0xa0);
    if (!Number.isFinite(n)) return `${sizeOf("byte", false).format(0)}${nbsp}B`;
    const { unit, value } = byteUnit(n);
    const text = sizeText(sizeOf(unit, signed), value);
    return unit === "byte" ? `${text}${nbsp}B` : text;
  };
  const parts = (["day", "hour", "minute", "second"] as const).map((unit) => new Intl.NumberFormat(loc, { style: "unit", unit, unitDisplay: "short", maximumFractionDigits: 0 }));
  const list = new Intl.ListFormat(loc, { type: "unit", style: "narrow" });
  const relative = new Intl.RelativeTimeFormat(loc, { numeric: "auto", style: "short" });
  const clock = new Intl.DateTimeFormat(loc, { hour: "2-digit", minute: "2-digit", second: "2-digit" });
  const time = new Intl.DateTimeFormat(loc, { timeStyle: "short" });
  const weekday = new Intl.DateTimeFormat(loc, { weekday: "short", hour: "numeric", minute: "2-digit" });
  const date = new Intl.DateTimeFormat(loc, { dateStyle: "medium", timeStyle: "short" });
  return {
    locale: loc,
    bytes: (n) => size(n, false),
    bytesChange: (n) => size(n, true),
    duration: (ms) => {
      const s = Number.isFinite(ms) ? Math.max(0, Math.floor(ms / 1000)) : 0;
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
    ago: (ms, now, justNow) => {
      const s = Math.max(0, Math.round((now - ms) / 1000));
      if (s < 60) return justNow ?? relative.format(0, "second");
      let pick = AGE_STEPS[0] ?? [60, "minute"];
      for (const step of AGE_STEPS) if (s >= step[0]) pick = step;
      return relative.format(-Math.floor(s / pick[0]), pick[1]);
    },
    when: (ms, now) => {
      if (sameDay(ms, now)) return time.format(ms);
      const thisWeek = now - ms < 6 * DAY && ms <= now;
      return (thisWeek ? weekday : date).format(ms);
    },
    time: (ms) => time.format(ms),
    clock: (ms) => clock.format(ms),
  };
}

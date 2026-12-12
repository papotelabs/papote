// What a `ui-time` says and when it next changes: pure functions of the moment and the clock, so
// the component only holds a timer and a signal. Words come from `Intl` (relative time and units),
// never from literals, so the person's language is the text's.

import type { TimeMode } from "@papote/plugin";

/** What a `ui-time` node asks for, read from its props. */
export interface TimeSpec {
  /** The moment, in milliseconds since the epoch. */
  at: number;
  mode: TimeMode;
  /** The end of a `duration`; it stops there. */
  until: number | null;
  /** What a countdown shows once past; the zero duration when empty. */
  done: string;
  precision: "second" | "minute";
}

const SECOND = 1000;
const MINUTE = 60 * SECOND;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
/** Past ±8.64e15 ms `Date` is invalid, and formatting it throws. */
const MAX_MOMENT = 8.64e15;

/** Whether `v` is a moment `Date` can hold: a finite number of milliseconds within ±8.64e15. */
export function isMoment(v: unknown): v is number {
  return typeof v === "number" && Number.isFinite(v) && Math.abs(v) <= MAX_MOMENT;
}

/** The shortest and the longest a tick waits: a tick never spins, and a suspended computer is caught up within a minute. */
const MIN_DELAY = 250;
export const MAX_DELAY = MINUTE;

/**
 * `make`'s formatter for `key` (a locale, with its options), made once: a list of commits redraws
 * hundreds of times a minute, and building an `Intl` formatter is far dearer than using one.
 */
function cached<T>(cache: Map<string, T>, key: string, make: () => T): T {
  let made = cache.get(key);
  if (made === undefined) {
    made = make();
    cache.set(key, made);
  }
  return made;
}

const RELATIVE = new Map<string, Intl.RelativeTimeFormat>();
const UNITS = new Map<string, Intl.NumberFormat>();
const FULL = new Map<string, Intl.DateTimeFormat>();

/** The unit a relative time reads in, for a gap of `gap` milliseconds without its sign. */
function relativeUnit(gap: number): { unit: Intl.RelativeTimeFormatUnit; size: number } {
  if (gap < MINUTE) return { unit: "second", size: SECOND };
  if (gap < HOUR) return { unit: "minute", size: MINUTE };
  if (gap < DAY) return { unit: "hour", size: HOUR };
  return { unit: "day", size: DAY };
}

/** `4 s ago`, `in 2 min`, `now`, from `delta` = the moment minus now, in ms. */
export function relativeText(delta: number, locale?: string): string {
  const { unit, size } = relativeUnit(Math.abs(delta));
  const count = Math.trunc(Math.abs(delta) / size);
  const signed = delta < 0 ? -count : count;
  return cached(RELATIVE, locale ?? "", () => new Intl.RelativeTimeFormat(locale, { numeric: "auto", style: "narrow" })).format(signed, unit);
}

/** The most units a duration shows: `1 h 4 min`, never `1 h 4 min 3 s`. */
const DURATION_UNITS = 2;

/** A length of `ms` as its two largest units in the person's language (`1 h 4 min`, `2 min 5 s`, `5 s`). */
export function durationText(ms: number, precision: "second" | "minute", locale?: string): string {
  const seconds = Math.max(0, Math.trunc(ms / SECOND));
  const parts: [number, string][] = [
    [Math.trunc(seconds / 86400), "day"],
    [Math.trunc((seconds % 86400) / 3600), "hour"],
    [Math.trunc((seconds % 3600) / 60), "minute"],
    [seconds % 60, "second"],
  ];
  const kept = precision === "minute" ? parts.slice(0, 3) : parts;
  const first = kept.findIndex(([n]) => n > 0);
  // Nothing in the units kept (under a minute at minute precision): the smallest unit, as zero.
  const shown = first < 0 ? kept.slice(-1) : kept.slice(first, first + DURATION_UNITS);
  return shown
    .map(([n, unit]) => cached(UNITS, `${locale ?? ""} ${unit}`, () => new Intl.NumberFormat(locale, { style: "unit", unit, unitDisplay: "narrow" })).format(n))
    .join(" ");
}

/** The full date and time of a moment, for the tooltip. */
export function fullTime(at: number, locale?: string): string {
  return cached(FULL, locale ?? "", () => new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeStyle: "medium" })).format(new Date(at));
}

/** The text of `spec` at `now`. */
export function timeText(spec: TimeSpec, now: number, locale?: string): string {
  switch (spec.mode) {
    case "relative":
      return relativeText(spec.at - now, locale);
    case "duration":
      return durationText((spec.until ?? now) - spec.at, spec.precision, locale);
    case "countdown": {
      const left = spec.at - now;
      if (left <= 0 && spec.done !== "") return spec.done;
      // A countdown rounds up: `1 s` is shown until the last millisecond of it.
      return durationText(Math.ceil(Math.max(0, left) / SECOND) * SECOND, spec.precision, locale);
    }
  }
}

/**
 * How long until the text of `spec` may change after `now`, in ms; `null` when it never will (a
 * duration with an end, a countdown that is over). Within {@link MIN_DELAY} and {@link MAX_DELAY}.
 */
export function nextTickMs(spec: TimeSpec, now: number): number | null {
  const clamp = (ms: number) => Math.min(MAX_DELAY, Math.max(MIN_DELAY, ms));
  switch (spec.mode) {
    case "relative": {
      const delta = spec.at - now;
      const { size } = relativeUnit(Math.abs(delta));
      const rest = Math.abs(delta) % size;
      // Past: the count grows with the gap, at the next whole unit. Future: it shrinks, when the gap drops under the count's unit.
      return clamp(delta <= 0 ? size - rest : rest + 1);
    }
    case "duration": {
      if (spec.until !== null) return null;
      const unit = spec.precision === "minute" ? MINUTE : SECOND;
      return clamp(unit - (Math.max(0, now - spec.at) % unit));
    }
    case "countdown": {
      const left = spec.at - now;
      if (left <= 0) return null;
      const unit = spec.precision === "minute" ? MINUTE : SECOND;
      return clamp((left % unit) + 1);
    }
  }
}

/** A `ui-time` node's fields as a {@link TimeSpec}; `null` when `at` is no moment (nothing is drawn). */
export function timeSpecOf(fields: Record<string, unknown>): TimeSpec | null {
  const at = fields.at;
  if (!isMoment(at)) return null;
  const mode: TimeMode = fields.mode === "duration" || fields.mode === "countdown" ? fields.mode : "relative";
  const end = fields.until;
  const until = isMoment(end) ? end : null;
  return {
    at,
    mode,
    until: mode === "duration" ? until : null,
    done: typeof fields.done === "string" ? fields.done : "",
    precision: fields.precision === "minute" ? "minute" : "second",
  };
}

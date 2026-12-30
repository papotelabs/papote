// Days as the Calendar keeps them: `YYYY-MM-DD` text, the file's form, computed in UTC so no time
// zone or daylight-saving change moves a day. "Today" is the person's own day (the worker's local
// clock). The week's first day comes from the locale (`Intl.Locale`'s week info, else its region).

import { supported } from "@papote/plugin/view";

/** A day written `YYYY-MM-DD`. */
export type Day = string;
/** A month written `YYYY-MM`. */
export type Month = string;

const DAY = /^(\d{4})-(\d{2})-(\d{2})$/;
const MS_PER_DAY = 86_400_000;

const pad = (n: number, width = 2): string => String(n).padStart(width, "0");

/** The day of a UTC date. */
export function dayOf(date: Date): Day {
  return `${pad(date.getUTCFullYear(), 4)}-${pad(date.getUTCMonth() + 1)}-${pad(date.getUTCDate())}`;
}

/** The person's day today, by the local clock. */
export function today(now: Date = new Date()): Day {
  return `${pad(now.getFullYear(), 4)}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
}

/** Whether `s` is a real day written `YYYY-MM-DD` (years 1000 to 9999, as the backend reads them). */
export function isDay(s: string): s is Day {
  const m = DAY.exec(s);
  if (!m) return false;
  const [y, mo, d] = [Number(m[1]), Number(m[2]), Number(m[3])];
  if (y < 1000 || mo < 1 || mo > 12 || d < 1) return false;
  return d <= daysInMonth(y, mo);
}

/** Whether `s` is a time written `HH:MM`, 00:00 to 23:59. */
export function isTime(s: string): boolean {
  const m = /^(\d{2}):(\d{2})$/.exec(s);
  return m !== null && Number(m[1]) < 24 && Number(m[2]) < 60;
}

/** The days of month `m` (1 to 12) of year `y`. */
export function daysInMonth(y: number, m: number): number {
  return new Date(Date.UTC(y, m, 0)).getUTCDate();
}

/** The UTC midnight of a day (a day already checked). */
export function dateOf(day: Day): Date {
  return new Date(`${day}T00:00:00Z`);
}

/** The day `n` days after `day` (before, when negative). */
export function addDays(day: Day, n: number): Day {
  return dayOf(new Date(dateOf(day).getTime() + n * MS_PER_DAY));
}

/** The weekday of a day, 0 for Sunday to 6 for Saturday. */
export function weekday(day: Day): number {
  return dateOf(day).getUTCDay();
}

/** The month a day is in. */
export function monthOf(day: Day): Month {
  return day.slice(0, 7);
}

/** The month `n` months after `month` (before, when negative). */
export function addMonths(month: Month, n: number): Month {
  const [y, m] = month.split("-").map(Number) as [number, number];
  return dayOf(new Date(Date.UTC(y, m - 1 + n, 1))).slice(0, 7);
}

/** The first day of a month. */
export function firstOf(month: Month): Day {
  return `${month}-01`;
}

/** The last day of a month. */
export function lastOf(month: Month): Day {
  return addDays(firstOf(addMonths(month, 1)), -1);
}

/** The same day of the month in `month`, or its last day when it has fewer (31 → 30). */
export function sameDayIn(day: Day, month: Month): Day {
  const [y, m] = month.split("-").map(Number) as [number, number];
  return `${month}-${pad(Math.min(Number(day.slice(8, 10)), daysInMonth(y, m)))}`;
}

/**
 * Where Page Up (`step` -1) or Page Down (1) goes from `day`: in the month, the same day of the
 * previous or next month (with `shift`, of the year); in the week (`byWeek`), the same weekday of the
 * previous or next week (with `shift`, the same day of the month). A day the month lacks becomes its
 * last: January 31 goes to February 28 or 29, February 29 a year on to February 28.
 */
export function pageDay(day: Day, step: -1 | 1, shift: boolean, byWeek: boolean): Day {
  if (byWeek && !shift) return addDays(day, 7 * step);
  return sameDayIn(day, addMonths(monthOf(day), byWeek ? step : (shift ? 12 : 1) * step));
}

/** Regions whose week starts on Sunday, for a runtime without `Intl.Locale` week info. */
const SUNDAY_REGIONS = new Set([
  "AG", "AS", "BD", "BR", "BS", "BT", "BW", "BZ", "CA", "CN", "CO", "DM", "DO", "ET", "GT", "GU", "HK", "HN", "ID", "IL", "IN", "JM",
  "JP", "KE", "KH", "KR", "LA", "MH", "MM", "MO", "MT", "MX", "MZ", "NI", "NP", "PA", "PE", "PH", "PK", "PR", "PT", "PY", "SA", "SG",
  "SV", "TH", "TT", "TW", "UM", "US", "VE", "VI", "WS", "YE", "ZA", "ZW",
]);
/** Regions whose week starts on Saturday. */
const SATURDAY_REGIONS = new Set(["AE", "AF", "BH", "DJ", "DZ", "EG", "IQ", "IR", "JO", "KW", "LY", "OM", "QA", "SD", "SY"]);

interface WeekInfo {
  firstDay?: unknown;
}

/** The week's first day in `locale`, 0 for Sunday to 6 for Saturday. */
export function weekStart(locale: string): number {
  let loc: Intl.Locale;
  try {
    loc = new Intl.Locale(supported(locale));
  } catch {
    return 1;
  }
  // `getWeekInfo()` (the current form) or `weekInfo` (the older getter): 1 is Monday, 7 Sunday.
  const withInfo = loc as Intl.Locale & { getWeekInfo?: () => WeekInfo; weekInfo?: WeekInfo };
  let info: WeekInfo | undefined;
  try {
    info = typeof withInfo.getWeekInfo === "function" ? withInfo.getWeekInfo() : withInfo.weekInfo;
  } catch {
    info = undefined;
  }
  if (typeof info?.firstDay === "number" && info.firstDay >= 1 && info.firstDay <= 7) return info.firstDay % 7;
  const region = loc.maximize().region ?? "";
  if (SUNDAY_REGIONS.has(region)) return 0;
  return SATURDAY_REGIONS.has(region) ? 6 : 1;
}

/** The seven days of the week `day` is in, from the week's first day (0 Sunday). */
export function weekOf(day: Day, firstDay: number): Day[] {
  const start = addDays(day, -((weekday(day) - firstDay + 7) % 7));
  return Array.from({ length: 7 }, (_, i) => addDays(start, i));
}

/** The days a month's grid shows: whole weeks from the week of its first day to that of its last. */
export function monthGrid(month: Month, firstDay: number): Day[] {
  const first = firstOf(month);
  const start = addDays(first, -((weekday(first) - firstDay + 7) % 7));
  const last = lastOf(month);
  const end = addDays(last, (firstDay + 6 - weekday(last) + 7) % 7);
  const days: Day[] = [];
  for (let d = start; d <= end; d = addDays(d, 1)) days.push(d);
  return days;
}

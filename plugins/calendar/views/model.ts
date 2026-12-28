// What the backend answers and takes, checked as any input before it is drawn (a file written by
// hand or by a later version may hold anything), and the event form's checks, the backend's own
// (backend/src/event.rs) so the person reads what is wrong before the call.

import { isDay, isTime, type Day } from "./dates.ts";

/** The event every view of the plugin hears after a change (`CHANGED` in backend/src/plugin.rs). */
export const CHANGED = "changed";
/** The Calendar tab's id, its address `/w/<workspace>/calendar`. */
export const TAB_ID = "calendar";
export const MAX_TITLE = 200;
export const MAX_NOTE = 2000;
/** The bounds of a repeat's interval and count (backend/src/repeat.rs). */
export const MAX_INTERVAL = 99;
export const MAX_COUNT = 999;

export const EVERY = ["daily", "weekly", "monthly", "yearly"] as const;
export type Every = (typeof EVERY)[number];

/** How an event repeats from its first day: every `interval` days, weeks…, until a day or `count` times. */
export interface Repeat {
  every: Every;
  interval?: number;
  until?: Day;
  count?: number;
}

/** An event on one day: a repeating event's `first` is its first day, `date` the day listed. */
export interface CalendarEvent {
  id: string;
  title: string;
  date: Day;
  start?: string;
  end?: string;
  note?: string;
  first?: Day;
  repeat?: Repeat;
}

const isEvery = (v: unknown): v is Every => typeof v === "string" && (EVERY as readonly string[]).includes(v);
const optionalCount = (v: unknown, max: number) => v === undefined || (typeof v === "number" && Number.isInteger(v) && v >= 1 && v <= max);

export function isRepeat(v: unknown): v is Repeat {
  if (typeof v !== "object" || v === null) return false;
  const r = v as Record<string, unknown>;
  return (
    isEvery(r.every) &&
    optionalCount(r.interval, MAX_INTERVAL) &&
    optionalCount(r.count, MAX_COUNT) &&
    (r.until === undefined || (typeof r.until === "string" && isDay(r.until)))
  );
}

/**
 * A key for one day of an event: a repeating event's id is shared by all its days. The id and the
 * day as a JSON pair, so no id of one event can spell another's key (an id may hold any character).
 */
export function occurrenceKey(e: CalendarEvent): string {
  return JSON.stringify([e.id, e.repeat ? e.date : null]);
}

/** `list`'s answer: the events in order, how many later ones it left out, and why the file cannot be read. */
export interface Listed {
  events: CalendarEvent[];
  /** The events after `events` that the backend did not send: an answer has a size limit (backend/src/plugin.rs). */
  more: number;
  problem: string | null;
}

const optionalText = (v: unknown): v is string | undefined => v === undefined || typeof v === "string";

export function isEvent(v: unknown): v is CalendarEvent {
  if (typeof v !== "object" || v === null) return false;
  const e = v as Record<string, unknown>;
  return (
    typeof e.id === "string" &&
    typeof e.title === "string" &&
    typeof e.date === "string" &&
    isDay(e.date) &&
    optionalText(e.start) &&
    optionalText(e.end) &&
    optionalText(e.note) &&
    (e.first === undefined || (typeof e.first === "string" && isDay(e.first))) &&
    (e.repeat === undefined || isRepeat(e.repeat))
  );
}

/** `list`'s answer, its events of another shape left out; null when it is not one. */
export function readListed(v: unknown): Listed | null {
  if (typeof v !== "object" || v === null) return null;
  const a = v as Record<string, unknown>;
  if (!Array.isArray(a.events)) return null;
  const problem = typeof a.problem === "string" ? a.problem : null;
  const more = typeof a.more === "number" && Number.isSafeInteger(a.more) && a.more > 0 ? a.more : 0;
  return { events: a.events.filter(isEvent), more, problem };
}

/** The events of each day. */
export function byDay(events: readonly CalendarEvent[]): Map<Day, CalendarEvent[]> {
  const out = new Map<Day, CalendarEvent[]>();
  for (const e of events) {
    const list = out.get(e.date);
    if (list) list.push(e);
    else out.set(e.date, [e]);
  }
  return out;
}

/** How a repeat ends, as the form offers it. */
export type Ends = "never" | "until" | "count";

/** The form's fields as typed. `every` "" is an event that does not repeat. */
export interface Draft {
  title: string;
  date: string;
  allDay: boolean;
  start: string;
  end: string;
  note: string;
  every: Every | "";
  interval: number | null;
  ends: Ends;
  until: string;
  count: number | null;
}

const NO_REPEAT = { every: "", interval: 1, ends: "never", until: "", count: null } as const;

/** A new event's draft on `day`. */
export function emptyDraft(day: Day): Draft {
  return { title: "", date: day, allDay: true, start: "", end: "", note: "", ...NO_REPEAT };
}

/** The draft of an existing event; a repeating one's day is its first day. */
export function draftOf(e: CalendarEvent): Draft {
  const r = e.repeat;
  const repeat = r
    ? { every: r.every, interval: r.interval ?? 1, ends: r.until ? "until" : r.count ? "count" : "never", until: r.until ?? "", count: r.count ?? null } as const
    : NO_REPEAT;
  return {
    title: e.title, date: e.first ?? e.date, allDay: e.start === undefined, start: e.start ?? "", end: e.end ?? "", note: e.note ?? "", ...repeat,
  };
}

/** What is wrong with a draft, as a key of the words (strings.ts) with its values. */
export type Problem =
  | { key: "titleEmpty" }
  | { key: "titleLong"; max: number }
  | { key: "dateBad" }
  | { key: "timeBad" }
  | { key: "startMissing" }
  | { key: "endBeforeStart" }
  | { key: "noteLong"; max: number }
  | { key: "intervalBad"; max: number }
  | { key: "untilBad" }
  | { key: "untilBefore" }
  | { key: "countBad"; max: number };

/** The form's fields a problem is told under. */
export type Field = "title" | "date" | "start" | "end" | "note" | "interval" | "until" | "count";
/** What is wrong with each field of a draft. */
export type Problems = Partial<Record<Field, Problem>>;

const inRange = (n: number | null, max: number): n is number => n !== null && Number.isInteger(n) && n >= 1 && n <= max;
/** A title or a note over `max` characters (as the backend counts them, by code point). */
export const tooLong = (text: string, max: number): boolean => [...text.trim()].length > max;

/** The draft's repeat rule, none when it does not repeat; what is wrong goes into `problems`. */
function repeatOf(d: Draft, date: string, problems: Problems): Repeat | undefined {
  if (d.every === "") return undefined;
  const repeat: Repeat = { every: d.every };
  if (!inRange(d.interval, MAX_INTERVAL)) problems.interval = { key: "intervalBad", max: MAX_INTERVAL };
  else if (d.interval !== 1) repeat.interval = d.interval;
  if (d.ends === "until") {
    if (!isDay(d.until)) problems.until = { key: "untilBad" };
    else if (d.until < date) problems.until = { key: "untilBefore" };
    else repeat.until = d.until;
  } else if (d.ends === "count") {
    if (inRange(d.count, MAX_COUNT)) repeat.count = d.count;
    else problems.count = { key: "countBad", max: MAX_COUNT };
  }
  return repeat;
}

/** The times of a timed event, or what is wrong with them, into `fields` and `problems`. */
function timesOf(d: Draft, fields: Record<string, unknown>, problems: Problems): void {
  const start = d.start.trim();
  const end = d.end.trim();
  if (start === "") problems.start = { key: "startMissing" };
  else if (isTime(start)) fields.start = start;
  else problems.start = { key: "timeBad" };
  if (end === "") return;
  if (!isTime(end)) problems.end = { key: "timeBad" };
  else if (fields.start !== undefined && end < start) problems.end = { key: "endBeforeStart" };
  else fields.end = end;
}

/**
 * The fields to send to `add` or `update`, or what is wrong with each field, all at once; without
 * `withRepeat`, the draft's rule is left out (one day of a repeating event).
 */
export function checkDraft(d: Draft, withRepeat = true): { fields: Record<string, unknown> } | { problems: Problems } {
  const problems: Problems = {};
  const title = d.title.trim();
  if (title === "") problems.title = { key: "titleEmpty" };
  else if (tooLong(title, MAX_TITLE)) problems.title = { key: "titleLong", max: MAX_TITLE };
  const date = d.date.trim();
  if (!isDay(date)) problems.date = { key: "dateBad" };
  const fields: Record<string, unknown> = { title, date };
  if (!d.allDay) timesOf(d, fields, problems);
  const note = d.note.trim();
  if (tooLong(note, MAX_NOTE)) problems.note = { key: "noteLong", max: MAX_NOTE };
  else if (note !== "") fields.note = note;
  const repeat = withRepeat ? repeatOf(d, date, problems) : undefined;
  if (repeat) fields.repeat = repeat;
  return Object.keys(problems).length > 0 ? { problems } : { fields };
}

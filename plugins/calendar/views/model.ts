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

export interface CalendarEvent {
  id: string;
  title: string;
  date: Day;
  start?: string;
  end?: string;
  note?: string;
}

/** `list`'s answer: the events in order, the file's version, and why the file cannot be read. */
export interface Listed {
  events: CalendarEvent[];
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
    optionalText(e.note)
  );
}

/** `list`'s answer, its events of another shape left out; null when it is not one. */
export function readListed(v: unknown): Listed | null {
  if (typeof v !== "object" || v === null) return null;
  const a = v as Record<string, unknown>;
  if (!Array.isArray(a.events)) return null;
  const problem = typeof a.problem === "string" ? a.problem : null;
  return { events: a.events.filter(isEvent), problem };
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

/** The form's fields as typed. */
export interface Draft {
  title: string;
  date: string;
  allDay: boolean;
  start: string;
  end: string;
  note: string;
}

/** A new event's draft on `day`. */
export function emptyDraft(day: Day): Draft {
  return { title: "", date: day, allDay: true, start: "", end: "", note: "" };
}

/** The draft of an existing event. */
export function draftOf(e: CalendarEvent): Draft {
  return { title: e.title, date: e.date, allDay: e.start === undefined, start: e.start ?? "", end: e.end ?? "", note: e.note ?? "" };
}

/** What is wrong with a draft, as a key of the words (strings.ts) with its values. */
export type Problem =
  | { key: "titleEmpty" }
  | { key: "titleLong"; max: number }
  | { key: "dateBad" }
  | { key: "timeBad"; time: string }
  | { key: "startMissing" }
  | { key: "endBeforeStart" }
  | { key: "noteLong"; max: number };

/** The fields to send to `add` or `update`, or what is wrong. */
export function checkDraft(d: Draft): { fields: Record<string, string> } | { problem: Problem } {
  const title = d.title.trim();
  if (title === "") return { problem: { key: "titleEmpty" } };
  if ([...title].length > MAX_TITLE) return { problem: { key: "titleLong", max: MAX_TITLE } };
  const date = d.date.trim();
  if (!isDay(date)) return { problem: { key: "dateBad" } };
  const fields: Record<string, string> = { title, date };
  if (!d.allDay) {
    const start = d.start.trim();
    const end = d.end.trim();
    for (const t of [start, end]) if (t !== "" && !isTime(t)) return { problem: { key: "timeBad", time: t } };
    if (start === "") return { problem: { key: "startMissing" } };
    fields.start = start;
    if (end !== "") {
      if (end < start) return { problem: { key: "endBeforeStart" } };
      fields.end = end;
    }
  }
  const note = d.note.trim();
  if ([...note].length > MAX_NOTE) return { problem: { key: "noteLong", max: MAX_NOTE } };
  if (note !== "") fields.note = note;
  return { fields };
}

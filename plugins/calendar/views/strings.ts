// The Calendar's words, by key with named placeholders, and its dates in the person's locale
// (wiki: UI component guidelines › 1. Text: i18n). English words only until Papote gives plugins
// catalogues; dates, weekdays, times, numbers and plurals follow the view's locale all the same.

import { catalogue, supported, type Words } from "@papote/plugin/view";
import { addDays, dateOf, type Day, type Month } from "./dates.ts";
import type { CalendarEvent, Problem } from "./model.ts";

const EN = {
  title: "Calendar",
  meta: "Events kept in .papote/calendar/events.json",
  actions: "Calendar actions",
  moreActions: "More actions",
  previous: "Previous month",
  next: "Next month",
  today: "Today",
  add: "Add event",
  mode: "View",
  modeMonth: "Month",
  modeAgenda: "Agenda",
  grid: "Days of {month}",
  dayLabel: "{date}",
  dayToday: "{date}, today",
  "dayEvents.one": "{date}, {count} event",
  "dayEvents.other": "{date}, {count} events",
  "dayEventsToday.one": "{date}, today, {count} event",
  "dayEventsToday.other": "{date}, today, {count} events",
  "more.one": "+{count} more",
  "more.other": "+{count} more",
  dayEmpty: "No event on this day.",
  agendaEmpty: "No event in {month}.",
  agendaLabel: "Events of {month}",
  dayListLabel: "Events of {date}",
  allDay: "All day",
  edit: "Edit {title}",
  remove: "Delete {title}",
  formAdd: "Add an event",
  formEdit: "Edit the event",
  formSave: "Save",
  formCancel: "Cancel",
  fieldTitle: "Title",
  fieldDate: "Day",
  fieldDateHint: "Written YYYY-MM-DD, as 2026-12-31.",
  fieldAllDay: "All day",
  fieldStart: "Starts",
  fieldEnd: "Ends",
  fieldTimeHint: "HH:MM, 24-hour. The end may be left empty.",
  fieldNote: "Note",
  titleEmpty: "Give the event a title.",
  titleLong: "The title is longer than {max} characters.",
  dateBad: "Write the day as YYYY-MM-DD, as 2026-12-31.",
  timeBad: "{time} is not a time written HH:MM, from 00:00 to 23:59.",
  startMissing: "Give a start time, or tick All day.",
  endBeforeStart: "The event ends before it starts.",
  noteLong: "The note is longer than {max} characters.",
  confirmTitle: "Delete this event?",
  confirmText: "{title}, {date}. This cannot be undone here.",
  confirmDelete: "Delete",
  readFailed: "Could not read the calendar: {reason}",
  unreadable: "{file} cannot be read, so the Calendar leaves it as it is: {reason}",
  saveFailed: "Not saved: {reason}",
  removeFailed: "Not deleted: {reason}",
  backendOther: "the backend answered something else",
  panelEmpty: "Nothing in the next {days} days.",
  panelUpcoming: "Upcoming events",
  panelOpen: "Open the calendar",
  panelMonth: "{month}",
  relToday: "Today",
  relTomorrow: "Tomorrow",
} as const;

export type Key = keyof typeof EN;

const words = catalogue<Key>(EN);

/** The Calendar's words and date formats in one locale. */
export interface Strings extends Words<Key> {
  /** `December 2026`. */
  month(month: Month): string;
  /** `Saturday 19 December 2026`, as the locale writes it. */
  longDay(day: Day): string;
  /** `Sat 19 Dec`. */
  shortDay(day: Day): string;
  /** The day of the month in the locale's digits: `19`. */
  dayNumber(day: Day): string;
  /** The short names of the seven weekdays, from `firstDay` (0 Sunday). */
  weekdays(firstDay: number): string[];
  /** `09:00`, or `9:00 AM`, as the locale writes a time. */
  time(hhmm: string): string;
  /** `All day`, `09:00`, or `09:00 – 10:30`. */
  when(e: CalendarEvent): string;
  /** A form problem, in words. */
  problem(p: Problem): string;
}

/** A date formatter, always in UTC: the days are UTC midnights (dates.ts). */
const formatter = (loc: string, options: Intl.DateTimeFormatOptions) => new Intl.DateTimeFormat(loc, { ...options, timeZone: "UTC" });

export function strings(locale: string): Strings {
  const loc = supported(locale);
  const w = words(loc);
  const monthF = formatter(loc, { month: "long", year: "numeric" });
  const longF = formatter(loc, { weekday: "long", day: "numeric", month: "long", year: "numeric" });
  const shortF = formatter(loc, { weekday: "short", day: "numeric", month: "short" });
  const dayF = formatter(loc, { day: "numeric" });
  const weekdayF = formatter(loc, { weekday: "short" });
  const timeF = formatter(loc, { hour: "numeric", minute: "2-digit" });
  const time = (hhmm: string): string => {
    const [h, m] = hhmm.split(":").map(Number) as [number, number];
    return timeF.format(new Date(Date.UTC(2000, 0, 1, h, m)));
  };
  return {
    ...w,
    month: (month) => monthF.format(dateOf(`${month}-01`)),
    longDay: (day) => longF.format(dateOf(day)),
    shortDay: (day) => shortF.format(dateOf(day)),
    dayNumber: (day) => dayF.format(dateOf(day)),
    // 2000-01-02 was a Sunday.
    weekdays: (firstDay) => Array.from({ length: 7 }, (_, i) => weekdayF.format(dateOf(addDays("2000-01-02", (firstDay + i) % 7)))),
    time,
    when: (e) => {
      if (e.start === undefined) return w.t("allDay");
      return e.end === undefined ? time(e.start) : `${time(e.start)} – ${time(e.end)}`;
    },
    problem: (p) => {
      const { key, ...vars } = p;
      return w.t(key, vars);
    },
  };
}

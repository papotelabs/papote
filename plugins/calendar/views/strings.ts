// The Calendar's words, by key with named placeholders, and its dates in the person's locale
// (wiki: UI component guidelines › 1. Text: i18n). English words only until Papote gives plugins
// catalogues; dates, weekdays, times, numbers and plurals follow the view's locale all the same.

import { catalogue, supported, type Words } from "@papote/plugin/view";
import { addDays, dateOf, type Day, type Month } from "./dates.ts";
import type { CalendarEvent, Every, Problem, Repeat } from "./model.ts";

const EN = {
  title: "Calendar",
  meta: "Events kept in .papote/calendar/events.json",
  actions: "Calendar actions",
  moreActions: "More actions",
  previous: "Previous month",
  next: "Next month",
  previousWeek: "Previous week",
  nextWeek: "Next week",
  today: "Today",
  add: "Add event",
  mode: "View",
  modeMonth: "Month",
  modeWeek: "Week",
  modeAgenda: "Agenda",
  grid: "Days of {month}",
  weekGrid: "Days of the week {range}",
  dayLabel: "{date}",
  dayToday: "{date}, today",
  "dayEvents.one": "{date}, {count} event",
  "dayEvents.other": "{date}, {count} events",
  "dayEventsToday.one": "{date}, today, {count} event",
  "dayEventsToday.other": "{date}, today, {count} events",
  "more.one": "+{count} more",
  "more.other": "+{count} more",
  "listMore.one": "{count} more event is not shown in this list.",
  "listMore.other": "{count} more events are not shown in this list.",
  "readMore.one": "{count} later event is not shown: there are too many to read at once.",
  "readMore.other": "{count} later events are not shown: there are too many to read at once.",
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
  fieldFirstDate: "First day",
  fieldAllDay: "All day",
  fieldStart: "Starts",
  fieldEnd: "Ends",
  fieldTimeHint: "The end may be left empty.",
  fieldNote: "Note",
  fieldRepeat: "Repeats",
  repeatNone: "Does not repeat",
  fieldInterval: "Every",
  "unitDaily.one": "day",
  "unitDaily.other": "days",
  "unitWeekly.one": "week",
  "unitWeekly.other": "weeks",
  "unitMonthly.one": "month",
  "unitMonthly.other": "months",
  "unitYearly.one": "year",
  "unitYearly.other": "years",
  "everyDaily.one": "Every day",
  "everyDaily.other": "Every {count} days",
  "everyWeekly.one": "Every week",
  "everyWeekly.other": "Every {count} weeks",
  "everyMonthly.one": "Every month",
  "everyMonthly.other": "Every {count} months",
  "everyYearly.one": "Every year",
  "everyYearly.other": "Every {count} years",
  repeatUntil: "{rule}, until {date}",
  "repeatCount.one": "{rule}, once",
  "repeatCount.other": "{rule}, {count} times",
  fieldEnds: "Stops",
  endsNever: "Never",
  endsUntil: "On a day",
  endsCount: "After a number of times",
  fieldUntil: "Last day",
  fieldCount: "Times",
  fieldMonthlyHint: "Months without this day are skipped.",
  scope: "Change",
  scopeOne: "Only this day",
  scopeAll: "All its repeats",
  titleEmpty: "Give the event a title.",
  titleLong: "The title is longer than {max} characters.",
  dateBad: "Pick the event's day.",
  timeBad: "{time} is not a time of day.",
  startMissing: "Give a start time, or tick All day.",
  endBeforeStart: "The event ends before it starts.",
  noteLong: "The note is longer than {max} characters.",
  intervalBad: "Repeat every 1 to {max}.",
  untilBad: "Pick the last day it repeats on.",
  untilBefore: "The last day is before the first.",
  countBad: "Give a number of times from 1 to {max}.",
  confirmTitle: "Delete this event?",
  confirmText: "{title}, {date}. This cannot be undone here.",
  confirmDelete: "Delete",
  deleteScope: "Delete",
  deleteOne: "Only this day",
  deleteAll: "This event and all its repeats",
  readFailed: "Could not read the calendar: {reason}",
  unreadable: "{file} cannot be read, so the Calendar leaves it as it is: {reason}",
  saveFailed: "Could not save {title}: {reason}",
  removeFailed: "Could not delete {title}: {reason}",
  retry: "Retry",
  eventsNotLoaded: "Events not loaded",
  saving: "Saving {title}…",
  saved: "{title} was saved.",
  deleting: "Deleting {title}…",
  removed: "{title} was deleted.",
  backendOther: "the backend answered something else",
  panelEmpty: "Nothing in the next {days} days.",
  panelUpcoming: "Upcoming events",
  panelOpen: "Open Calendar",
  panelReading: "Reading the events…",
  panelMonth: "{month}",
  panelGrid: "Days of {month}, today {date}",
  panelHasEvents: "has events",
  panelTodayHasEvents: "today, has events",
  relToday: "Today",
  relTomorrow: "Tomorrow",
} as const;

export type Key = keyof typeof EN;

const words = catalogue<Key>(EN);

/** The plural keys (without `.one`/`.other`) of "Every N …" and of the interval's unit, by rule. */
export const EVERY_KEY = { daily: "everyDaily", weekly: "everyWeekly", monthly: "everyMonthly", yearly: "everyYearly" } as const satisfies Record<Every, string>;
export const UNIT_KEY = { daily: "unitDaily", weekly: "unitWeekly", monthly: "unitMonthly", yearly: "unitYearly" } as const satisfies Record<Every, string>;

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
  /** The short (`Mon`) or narrow (`M`) names of the seven weekdays, from `firstDay` (0 Sunday). */
  weekdays(firstDay: number, style?: "short" | "narrow"): string[];
  /** `09:00`, or `9:00 AM`, as the locale writes a time. */
  time(hhmm: string): string;
  /** `All day`, `09:00`, or `09:00 – 10:30`. */
  when(e: CalendarEvent): string;
  /** `Every 2 weeks, until Sat, Jan 2`. */
  repeat(r: Repeat): string;
  /** `Dec 14 – 20, 2026`, as the locale writes a range of days. */
  dayRange(from: Day, to: Day): string;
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
  const weekdayF = { short: formatter(loc, { weekday: "short" }), narrow: formatter(loc, { weekday: "narrow" }) };
  const timeF = formatter(loc, { hour: "numeric", minute: "2-digit" });
  const rangeF = formatter(loc, { day: "numeric", month: "short", year: "numeric" });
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
    weekdays: (firstDay, style = "short") => Array.from({ length: 7 }, (_, i) => weekdayF[style].format(dateOf(addDays("2000-01-02", (firstDay + i) % 7)))),
    time,
    when: (e) => {
      if (e.start === undefined) return w.t("allDay");
      return e.end === undefined ? time(e.start) : `${time(e.start)} – ${time(e.end)}`;
    },
    repeat: (r) => {
      const rule = w.plural(EVERY_KEY[r.every], r.interval ?? 1);
      if (r.until !== undefined) return w.t("repeatUntil", { rule, date: shortF.format(dateOf(r.until)) });
      return r.count === undefined ? rule : w.plural("repeatCount", r.count, { rule });
    },
    dayRange: (from, to) => {
      const range = rangeF as Intl.DateTimeFormat & { formatRange?: (a: Date, b: Date) => string };
      if (typeof range.formatRange === "function") return range.formatRange(dateOf(from), dateOf(to));
      return `${rangeF.format(dateOf(from))} – ${rangeF.format(dateOf(to))}`;
    },
    problem: (p) => {
      const { key, ...vars } = p;
      return w.t(key, vars);
    },
  };
}

// The parts of the Calendar tab's page: the month grid (seven columns that never fold, a button
// per day with its events' titles under it) and a list of events with Edit and Delete on each
// row. Each day is a framed `ui-panel` cell. Pure builders: the tab keeps the state and draws again when it changes.

import { el, type ElementNode } from "@papote/plugin/view";
import { monthOf, type Day, type Month } from "./dates.ts";
import type { CalendarEvent } from "./model.ts";
import type { Strings } from "./strings.ts";

/** How many titles a day's cell shows before "+N more". */
export const TITLES_PER_DAY = 3;

export interface GridInput {
  s: Strings;
  month: Month;
  days: readonly Day[];
  firstDay: number;
  today: Day;
  selected: Day;
  events: ReadonlyMap<Day, readonly CalendarEvent[]>;
  /** A narrow slot: the cells show a count instead of titles. */
  compact: boolean;
  pick: (day: Day) => void;
}

/** The accessible name of a day's button: its date, whether it is today, and its events. */
export function dayName(s: Strings, day: Day, today: Day, count: number): string {
  const date = s.longDay(day);
  const isToday = day === today;
  if (count === 0) return s.t(isToday ? "dayToday" : "dayLabel", { date });
  return s.plural(isToday ? "dayEventsToday" : "dayEvents", count, { date });
}

function dayCell(i: GridInput, day: Day): ElementNode<"ui-panel"> {
  const events = i.events.get(day) ?? [];
  const props: { label: string; size: "small"; tone?: "primary"; emphasis?: "low" | "high" } = {
    label: dayName(i.s, day, i.today, events.length),
    size: "small",
  };
  if (day === i.today) props.tone = "primary";
  if (day === i.selected) props.emphasis = "high";
  else if (monthOf(day) !== i.month) props.emphasis = "low";
  const button = el("ui-button", props, [i.s.dayNumber(day)], { press: () => i.pick(day) });
  const lines: ElementNode<"ui-text">[] = [];
  if (i.compact) {
    if (events.length > 0) lines.push(el("ui-text", { size: "small", tone: "primary" }, ["•".repeat(Math.min(events.length, 3))]));
  } else {
    for (const e of events.slice(0, TITLES_PER_DAY)) {
      const time = e.start === undefined ? "" : `${i.s.time(e.start)} `;
      lines.push(el("ui-text", { size: "small", truncate: true }, [`${time}${e.title}`]));
    }
    const more = events.length - TITLES_PER_DAY;
    if (more > 0) lines.push(el("ui-text", { size: "small", emphasis: "low" }, [i.s.plural("more", more)]));
  }
  // One framed box per day, holding its number and its titles: the grid stretches the boxes of a
  // week to its tallest, so a day's events stay inside its cell instead of hanging under a button.
  return el("ui-panel", {}, [el("ui-stack", { gap: 1, pad: 1 }, [button, ...lines])]);
}

/** The month's grid: the weekdays' names, then one cell per day. */
export function monthGrid(i: GridInput): ElementNode<"ui-grid"> {
  const heads = i.s.weekdays(i.firstDay).map((name) => el("ui-text", { size: "small", emphasis: "low" }, [name]));
  return el("ui-grid", { columns: 7, gap: 1, fold: false, label: i.s.t("grid", { month: i.s.month(i.month) }) }, [
    ...heads,
    ...i.days.map((d) => dayCell(i, d)),
  ]);
}

export interface RowsInput {
  s: Strings;
  label: string;
  empty: string;
  events: readonly CalendarEvent[];
  /** Whether each row says its day (the agenda) or not (one day's list). */
  withDay: boolean;
  edit: (e: CalendarEvent) => void;
  remove: (e: CalendarEvent) => void;
  /** A row was picked: its event. */
  select?: (e: CalendarEvent) => void;
}

/** A list of events, each with its time (and day), its note, and Edit and Delete buttons. */
export function eventList(i: RowsInput): ElementNode<"ui-item-list"> {
  const byId = new Map(i.events.map((e) => [e.id, e]));
  const rows = i.events.map((e) => {
    const when = i.withDay ? `${i.s.shortDay(e.date)} · ${i.s.when(e)}` : i.s.when(e);
    const detail = e.note === undefined ? when : `${when} · ${e.note}`;
    return el("ui-list-item", { key: e.id, label: e.title, detail, ...(e.start === undefined ? {} : { icon: "clock" }) }, [
      el("ui-icon-button", { icon: "pencil", label: i.s.t("edit", { title: e.title }) }, [], { press: () => i.edit(e) }),
      el("ui-icon-button", { icon: "trash-2", label: i.s.t("remove", { title: e.title }), tone: "danger" }, [], { press: () => i.remove(e) }),
    ]);
  });
  return el("ui-item-list", { label: i.label, empty: i.empty }, rows, {
    select: ({ key }) => {
      const e = byId.get(key);
      if (e && i.select) i.select(e);
    },
  });
}

// The parts of the Calendar tab's page: the month grid (seven columns that never fold, a button
// per day with its events' titles under it), the week (its seven days, each with all its events,
// folding to one day a row when narrow) and a list of events with Edit and Delete on each row.
// A day of the month is one light frame (a `ui-panel`) holding a borderless day button: today's
// number is in the accent colour, the picked day's button is filled; days of the next or last
// month have no frame. Pure builders: the tab keeps the state and draws again when it changes.

import { el, type ElementNode } from "@papote/plugin/view";
import { monthOf, type Day, type Month } from "./dates.ts";
import { occurrenceKey, type CalendarEvent } from "./model.ts";
import type { Strings } from "./strings.ts";

/** How many titles a day's cell of the month shows before "+N more". */
export const TITLES_PER_DAY = 3;

interface DaysInput {
  s: Strings;
  days: readonly Day[];
  today: Day;
  selected: Day;
  events: ReadonlyMap<Day, readonly CalendarEvent[]>;
  pick: (day: Day) => void;
}

export interface GridInput extends DaysInput {
  month: Month;
  firstDay: number;
  /** A narrow slot: the cells show a count instead of titles. */
  compact: boolean;
}

/** The accessible name of a day's button: its date, whether it is today, and its events. */
export function dayName(s: Strings, day: Day, today: Day, count: number): string {
  const date = s.longDay(day);
  const isToday = day === today;
  if (count === 0) return s.t(isToday ? "dayToday" : "dayLabel", { date });
  return s.plural(isToday ? "dayEventsToday" : "dayEvents", count, { date });
}

/** How a day's cell is drawn. */
interface CellLook {
  /** The button's text: the day's number, or its short name in the week. */
  text: string;
  /** The most titles shown before "+N more". */
  limit: number;
  /** Dots instead of titles (a narrow month). */
  dots: boolean;
  /** A frame around the cell (not for the days of another month). */
  framed: boolean;
}

function dayCell(i: DaysInput, day: Day, look: CellLook): ElementNode {
  const events = i.events.get(day) ?? [];
  // A borderless button, so the cell's frame is the day's one frame: the picked day filled, today
  // in the accent colour.
  const props: { label: string; size: "small"; tone?: "primary"; emphasis?: "low" } = {
    label: dayName(i.s, day, i.today, events.length),
    size: "small",
  };
  if (day === i.selected) props.tone = "primary";
  else {
    props.emphasis = "low";
    if (day === i.today) props.tone = "primary";
  }
  const button = el("ui-button", props, [look.text], { press: () => i.pick(day) });
  const lines: ElementNode<"ui-text">[] = [];
  if (look.dots) {
    if (events.length > 0) lines.push(el("ui-text", { size: "small", tone: "primary" }, ["•".repeat(Math.min(events.length, 3))]));
  } else {
    for (const e of events.slice(0, look.limit)) {
      const time = e.start === undefined ? "" : `${i.s.time(e.start)} `;
      lines.push(el("ui-text", { size: "small", truncate: true }, [`${time}${e.title}`]));
    }
    const more = events.length - look.limit;
    if (more > 0) lines.push(el("ui-text", { size: "small", emphasis: "low" }, [i.s.plural("more", more)]));
  }
  // The grid stretches the boxes of a week to its tallest, so a day's events stay inside its cell.
  const content = el("ui-stack", { gap: 1, pad: 1 }, [el("ui-row", { gap: 1 }, [button]), ...lines]);
  return look.framed ? el("ui-panel", {}, [content]) : content;
}

/** The month's grid: the weekdays' names, then one cell per day. */
export function monthGrid(i: GridInput): ElementNode<"ui-grid"> {
  const heads = i.s.weekdays(i.firstDay).map((name) => el("ui-text", { size: "small", emphasis: "low" }, [name]));
  return el("ui-grid", { columns: 7, gap: 1, fold: false, label: i.s.t("grid", { month: i.s.month(i.month) }) }, [
    ...heads,
    ...i.days.map((d) =>
      dayCell(i, d, { text: i.s.dayNumber(d), limit: TITLES_PER_DAY, dots: i.compact, framed: monthOf(d) === i.month }),
    ),
  ]);
}

/** The week's seven days, each framed with all its events in order; one day a row when narrow. */
export function weekGrid(i: DaysInput): ElementNode<"ui-grid"> {
  const range = i.s.dayRange(i.days[0] ?? i.selected, i.days[i.days.length - 1] ?? i.selected);
  return el("ui-grid", { columns: 7, gap: 1, fold: true, label: i.s.t("weekGrid", { range }) }, [
    ...i.days.map((d) => dayCell(i, d, { text: i.s.shortDay(d), limit: Infinity, dots: false, framed: true })),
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

/** A list of events, each with its time (and day), how it repeats, its note, and Edit and Delete buttons. */
export function eventList(i: RowsInput): ElementNode<"ui-item-list"> {
  const byKey = new Map(i.events.map((e) => [occurrenceKey(e), e]));
  const rows = i.events.map((e) => {
    const parts = [i.withDay ? `${i.s.shortDay(e.date)} · ${i.s.when(e)}` : i.s.when(e)];
    if (e.repeat) parts.push(i.s.repeat(e.repeat));
    if (e.note !== undefined) parts.push(e.note);
    const detail = parts.join(" · ");
    return el("ui-list-item", { key: occurrenceKey(e), label: e.title, detail, ...(e.start === undefined ? {} : { icon: "clock" }) }, [
      el("ui-icon-button", { icon: "pencil", label: i.s.t("edit", { title: e.title }) }, [], { press: () => i.edit(e) }),
      el("ui-icon-button", { icon: "trash-2", label: i.s.t("remove", { title: e.title }), tone: "danger" }, [], { press: () => i.remove(e) }),
    ]);
  });
  return el("ui-item-list", { label: i.label, empty: i.empty }, rows, {
    select: ({ key }) => {
      const e = byKey.get(key);
      if (e && i.select) i.select(e);
    },
  });
}

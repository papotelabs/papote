// The parts of the Calendar tab's page: the month grid (seven columns that never fold, a button
// per day with its events' titles under it), the week (its seven days, each with its events,
// folding to one day a row when narrow) and a list of events with Edit and Delete on each row.
// A day of the month is one light frame (a `ui-panel`) holding a borderless day button: today's
// number is in the accent colour, the picked day's button is filled; days of the next or last
// month have no frame. Pure builders: the tab keeps the state and draws again when it changes.
//
// The shell stops a view whose message passes 1,000,000 bytes or whose tree passes 20,000 nodes,
// and the tab draws its body in one message. So each part is bounded whatever the calendar holds:
// a day's cell by its titles (a title is at most 200 characters), a list by its rows and by the
// bytes of what they say (a note is up to 2,000 characters, and a row is three nodes). What is
// left out is counted under it.

import { el, type ElementNode } from "@papote/plugin/view";
import { monthOf, type Day, type Month } from "./dates.ts";
import { occurrenceKey, type CalendarEvent } from "./model.ts";
import type { Strings } from "./strings.ts";

/** How many titles a day's cell of the month shows before "+N more". */
export const TITLES_PER_DAY = 3;
/** How many titles a day of the week shows before "+N more". */
export const WEEK_TITLES_PER_DAY = 20;
/** The most rows a list of events shows; the others are counted under it. */
export const MAX_LIST_ROWS = 500;
/** The most bytes of rows a list sends: half a message, which leaves room for the grid above it. */
export const MAX_LIST_BYTES = 500_000;
/** What a row takes in a message besides its words: three nodes with their ids, tags and props' names. */
const ROW_BYTES = 600;

const encoder = new TextEncoder();
/** The bytes `text` takes in a message: its JSON text in UTF-8, as the shell counts it. */
const jsonBytes = (text: string): number => encoder.encode(JSON.stringify(text)).length;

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

/** The week's seven days, each framed with its events in order ({@link WEEK_TITLES_PER_DAY} at most, then a count); one day a row when narrow. */
export function weekGrid(i: DaysInput): ElementNode<"ui-grid"> {
  const range = i.s.dayRange(i.days[0] ?? i.selected, i.days[i.days.length - 1] ?? i.selected);
  return el("ui-grid", { columns: 7, gap: 1, fold: true, label: i.s.t("weekGrid", { range }) }, [
    ...i.days.map((d) => dayCell(i, d, { text: i.s.shortDay(d), limit: WEEK_TITLES_PER_DAY, dots: false, framed: true })),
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

/**
 * A list of events, each with its time (and day), how it repeats, its note, and Edit and Delete
 * buttons: the first {@link MAX_LIST_ROWS} that fit {@link MAX_LIST_BYTES}. Under it, when it
 * leaves some out, how many.
 */
export function eventList(i: RowsInput): ElementNode[] {
  const byKey = new Map<string, CalendarEvent>();
  const rows: ElementNode[] = [];
  let bytes = 0;
  for (const e of i.events) {
    if (rows.length >= MAX_LIST_ROWS) break;
    const key = occurrenceKey(e);
    const parts = [i.withDay ? `${i.s.shortDay(e.date)} · ${i.s.when(e)}` : i.s.when(e)];
    if (e.repeat) parts.push(i.s.repeat(e.repeat));
    if (e.note !== undefined) parts.push(e.note);
    const detail = parts.join(" · ");
    // Counted before the row is built: the title is sent three times, the row's label and its two buttons'.
    bytes += ROW_BYTES + jsonBytes(key) + jsonBytes(detail) + 3 * jsonBytes(e.title);
    if (bytes > MAX_LIST_BYTES) break;
    byKey.set(key, e);
    rows.push(
      el("ui-list-item", { key, label: e.title, detail, ...(e.start === undefined ? {} : { icon: "clock" }) }, [
        el("ui-icon-button", { icon: "pencil", label: i.s.t("edit", { title: e.title }) }, [], { press: () => i.edit(e) }),
        el("ui-icon-button", { icon: "trash-2", label: i.s.t("remove", { title: e.title }), tone: "danger" }, [], { press: () => i.remove(e) }),
      ]),
    );
  }
  const list = el("ui-item-list", { label: i.label, empty: i.empty }, rows, {
    select: ({ key }) => {
      const e = byKey.get(key);
      if (e && i.select) i.select(e);
    },
  });
  const left = i.events.length - rows.length;
  return left > 0 ? [list, el("ui-text", { size: "small", emphasis: "low" }, [i.s.plural("listMore", left)])] : [list];
}

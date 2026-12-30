// The parts of the Calendar tab's page: the month grid (the weekdays' names in a grid of their own,
// then seven columns of days that never fold, a button per day with its events' titles under it),
// the week (its seven days side by side in tall cells, or one day a row in a compact slot) and a
// table of events with Edit and Delete on each row. A day is one light frame (a `ui-panel`) holding
// a borderless day button: today's number is in the accent colour, the picked day's button is
// filled; days of the next or last month have no frame. The day buttons of a grid are one Tab stop
// (`roving`), on the picked day; the arrows move between days, and Page Up and Page Down tell the
// tab (`page`), which picks the day a month away (a year with Shift) in the month, a week away (a
// month with Shift) in the week. Pure builders: the tab keeps the state and draws again when it
// changes.
//
// A cell's rows are fixed (`fixedRows`: a month's day is one row of 6rem, a week's day
// {@link WEEK_ROWS}), so every week of the month is as tall as the others, and a cell holds no more
// than fits it: what is left out is counted ("+N more"), never cut off unseen. A narrow month shows
// dots, one line in every day, so its weeks stay even without tall rows.
//
// The shell stops a view whose message passes 1,000,000 bytes or whose tree passes 20,000 nodes,
// and the tab draws its body in one message. So each part is bounded whatever the calendar holds:
// a day's cell by its titles (a title is at most 200 characters), a list by its rows and by the
// bytes of what they say (a note is up to 2,000 characters). What is left out is counted under it.

import { el, type ElementNode } from "@papote/plugin/view";
import { monthOf, type Day, type Month } from "./dates.ts";
import { occurrenceKey, type CalendarEvent } from "./model.ts";
import type { Strings } from "./strings.ts";

/** The lines a month's day shows under its number: titles, or the first ones and "+N more". */
export const TITLES_PER_DAY = 2;
/** A week's day in a regular slot is this many of the grid's rows (6rem each) tall. */
export const WEEK_ROWS = 4;
/** The lines of small text a week's day holds under its button, the gaps between events included; a title takes one per {@link WEEK_LINE_CHARS} characters. */
export const WEEK_LINES = 17;
/** The characters of a line of a week's day, counted low: a column is a seventh of a tab of 48rem at the least. */
const WEEK_LINE_CHARS = 14;
/** The most characters of a title in a week's day; a longer one ends with "…" (whole in the list under the grid). */
const WEEK_TITLE = 48;
/** The most characters of the line under a title in a list: how it repeats and its note, whole in the form. */
const DETAIL = 160;
/** The most rows a list of events shows; the others are counted under it. */
export const MAX_LIST_ROWS = 500;
/** The most bytes of rows a list sends: half a message, which leaves room for the grid above it. */
export const MAX_LIST_BYTES = 500_000;
/** What a row takes in a message besides its words: seven nodes with their ids, tags and props' names. */
const ROW_BYTES = 800;

const encoder = new TextEncoder();
/** The bytes `text` takes in a message: its JSON text in UTF-8, as the shell counts it. */
const jsonBytes = (text: string): number => encoder.encode(JSON.stringify(text)).length;
const chars = (text: string): number => [...text].length;
const shorten = (text: string, max: number): string => (chars(text) > max ? `${[...text].slice(0, max - 1).join("")}…` : text);
const small = (text: string, low = false) => el("ui-text", low ? { size: "small", emphasis: "low" } : { size: "small" }, [text]);

interface DaysInput {
  s: Strings;
  days: readonly Day[];
  today: Day;
  selected: Day;
  events: ReadonlyMap<Day, readonly CalendarEvent[]>;
  /** A narrow slot: a month shows dots instead of titles, a week one day a row. */
  compact: boolean;
  pick: (day: Day) => void;
  /** Page Up (`step` -1) or Page Down (1) on the day `key`'s button, `shift` when Shift was held. */
  page: (key: string, step: -1 | 1, shift: boolean) => void;
}

export interface GridInput extends DaysInput {
  month: Month;
  firstDay: number;
}

/** The accessible name of a day's button: `date` (the text it shows, or more), whether it is today, and its events. */
export function dayName(s: Strings, date: string, isToday: boolean, count: number): string {
  if (count === 0) return s.t(isToday ? "dayToday" : "dayLabel", { date });
  return s.plural(isToday ? "dayEventsToday" : "dayEvents", count, { date });
}

/** How a day's cell is drawn. */
interface CellLook {
  /** The button's text: the day's number, or its short name in the week. */
  text: string;
  /** The date in the button's name: it holds the text shown. */
  name: string;
  /** What stands under the button. */
  lines: (events: readonly CalendarEvent[]) => ElementNode[];
  /** A frame around the cell (not for the days of another month). */
  framed: boolean;
  /** The grid's rows the cell takes, in a grid of fixed rows. */
  rows?: number;
}

function dayCell(i: DaysInput, day: Day, look: CellLook): ElementNode<"ui-grid-cell"> {
  const events = i.events.get(day) ?? [];
  // A borderless button, so the cell's frame is the day's one frame: the picked day filled, today
  // in the accent colour.
  const props: { label: string; size: "small"; tone?: "primary"; emphasis?: "low" } = {
    label: dayName(i.s, look.name, day === i.today, events.length),
    size: "small",
  };
  if (day === i.selected) props.tone = "primary";
  else {
    props.emphasis = "low";
    if (day === i.today) props.tone = "primary";
  }
  const button = el("ui-button", props, [look.text], { press: () => i.pick(day) });
  const content = el("ui-stack", { gap: 1, pad: 1 }, [el("ui-row", { gap: 1 }, [button]), ...look.lines(events)]);
  return el("ui-grid-cell", look.rows === undefined ? { key: day } : { key: day, rows: look.rows }, [look.framed ? el("ui-panel", {}, [content]) : content]);
}

/** A month's day: its first titles on one line each, the last line "+N more" when they do not all fit. */
function monthLines(s: Strings, events: readonly CalendarEvent[]): ElementNode[] {
  const shown = events.length > TITLES_PER_DAY ? TITLES_PER_DAY - 1 : events.length;
  const lines: ElementNode[] = events.slice(0, shown).map((e) =>
    el("ui-text", { size: "small", truncate: true }, [e.start === undefined ? e.title : `${s.time(e.start)} ${e.title}`]),
  );
  if (events.length > shown) lines.push(small(s.plural("more", events.length - shown), true));
  return lines;
}

/** A narrow month's day: a dot an event (three at most), or an empty line, so every day is as tall. */
const dotLine = (events: readonly CalendarEvent[]): ElementNode[] => [
  el("ui-text", { size: "small", tone: "primary" }, [events.length > 0 ? "•".repeat(Math.min(events.length, 3)) : "\u00a0"]),
];

/** A week's day: each event's time on a line of its own, its title wrapping under it, as many as {@link WEEK_LINES} hold, then "+N more". */
function weekLines(s: Strings, events: readonly CalendarEvent[]): ElementNode[] {
  const lines: ElementNode[] = [];
  let used = 0;
  for (const [n, e] of events.entries()) {
    const title = shorten(e.title, WEEK_TITLE);
    const cost = (e.start === undefined ? 0 : 1) + Math.max(1, Math.ceil(chars(title) / WEEK_LINE_CHARS));
    // The last event needs no line kept for the count.
    if (used + cost > WEEK_LINES - (n < events.length - 1 ? 1 : 0)) break;
    used += cost;
    lines.push(el("ui-stack", { gap: 0 }, [...(e.start === undefined ? [] : [small(s.time(e.start), true)]), small(title)]));
  }
  if (lines.length < events.length) lines.push(small(s.plural("more", events.length - lines.length), true));
  return lines;
}

/** A grid of days' Page Up and Page Down, handed to the tab. */
const paging = (i: DaysInput) => ({ page: ({ key, step, shift }: { key: string; step: -1 | 1; shift: boolean }) => i.page(key, step, shift) });

/** The month: the weekdays' names, then a grid of one cell per day, its rows all as tall. */
export function monthGrid(i: GridInput): ElementNode<"ui-stack"> {
  const heads = i.s.weekdays(i.firstDay).map((name) => small(name, true));
  const cells = i.days.map((d) => dayCell(i, d, {
    text: i.s.dayNumber(d),
    name: i.s.longDay(d),
    lines: i.compact ? dotLine : (events) => monthLines(i.s, events),
    framed: monthOf(d) === i.month,
    ...(i.compact ? {} : { rows: 1 }),
  }));
  const label = i.s.t("grid", { month: i.s.month(i.month) });
  return el("ui-stack", { gap: 1 }, [
    el("ui-grid", { columns: 7, gap: 1, fold: false }, heads),
    el("ui-grid", { columns: 7, gap: 1, fold: false, fixedRows: !i.compact, roving: true, rovingKey: i.selected, label }, cells, paging(i)),
  ]);
}

/** The week's seven days, framed, each with its events in order; tall cells side by side, or one day a row in a compact slot. */
export function weekGrid(i: DaysInput): ElementNode<"ui-grid"> {
  const range = i.s.dayRange(i.days[0] ?? i.selected, i.days[i.days.length - 1] ?? i.selected);
  const cells = i.days.map((d) => {
    const text = i.s.shortDay(d);
    return dayCell(i, d, { text, name: text, lines: (events) => weekLines(i.s, events), framed: true, ...(i.compact ? {} : { rows: WEEK_ROWS }) });
  });
  const label = i.s.t("weekGrid", { range });
  return el("ui-grid", { columns: 7, gap: 1, fold: i.compact, fixedRows: !i.compact, roving: true, rovingKey: i.selected, label }, cells, paging(i));
}

export interface RowsInput {
  s: Strings;
  label: string;
  empty: string;
  events: readonly CalendarEvent[];
  /** Whether the table has a Day column (the agenda) or not (one day's list). */
  withDay: boolean;
  /** A narrow slot: the day and the time stand over the title, in one column. */
  compact: boolean;
  edit: (e: CalendarEvent) => void;
  remove: (e: CalendarEvent) => void;
  /** A row was picked: its event. */
  select?: (e: CalendarEvent) => void;
}

/** One event's row: its day (the first of the day's rows only), its time, its title over how it repeats and its note, then Edit and Delete. In a narrow slot the day and time are a line over the title. */
function eventRow(i: RowsInput, e: CalendarEvent, key: string, detail: string, day: string | null): ElementNode<"ui-table-row"> {
  const at = [...(day === null ? [] : [day]), i.s.when(e)];
  const event = el("ui-stack", { gap: 0 }, [
    ...(i.compact ? [small(at.filter((part) => part !== "").join(" · "), true)] : []),
    el("ui-text", {}, [e.title]),
    ...(detail === "" ? [] : [small(detail, true)]),
  ]);
  const actions = el("ui-row", { gap: 1, justify: "end" }, [
    el("ui-icon-button", { icon: "pencil", label: i.s.t("edit", { title: e.title }) }, [], { press: () => i.edit(e) }),
    el("ui-icon-button", { icon: "trash-2", label: i.s.t("remove", { title: e.title }), tone: "danger" }, [], { press: () => i.remove(e) }),
  ]);
  return el("ui-table-row", { key }, [...(i.compact ? [] : at), event, actions]);
}

/**
 * A table of events, one row each, the first {@link MAX_LIST_ROWS} that fit {@link MAX_LIST_BYTES};
 * under it, when it leaves some out, how many. No event: an empty state, whose action is the
 * header's Add event.
 */
export function eventList(i: RowsInput): ElementNode[] {
  if (i.events.length === 0) return [el("ui-empty", { icon: "calendar", title: i.empty, text: i.s.t("emptyText") })];
  const byKey = new Map<string, CalendarEvent>();
  const rows: ElementNode<"ui-table-row">[] = [];
  let bytes = 0;
  let lastDay: Day | null = null;
  for (const e of i.events) {
    if (rows.length >= MAX_LIST_ROWS) break;
    const key = occurrenceKey(e);
    const detail = shorten([...(e.repeat ? [i.s.repeat(e.repeat)] : []), ...(e.note === undefined ? [] : [e.note])].join(" · "), DETAIL);
    // Counted before the row is built: the title is sent three times, the row's and its two buttons'.
    bytes += ROW_BYTES + jsonBytes(key) + jsonBytes(detail) + 3 * jsonBytes(e.title);
    if (bytes > MAX_LIST_BYTES) break;
    byKey.set(key, e);
    rows.push(eventRow(i, e, key, detail, i.withDay ? (e.date === lastDay ? "" : i.s.shortDay(e.date)) : null));
    lastDay = e.date;
  }
  const columns = [
    ...(i.withDay && !i.compact ? [{ label: i.s.t("colDay") }] : []),
    ...(i.compact ? [] : [{ label: i.s.t("colTime") }]),
    { label: i.s.t("colEvent") },
    { label: i.s.t("colActions"), align: "end" as const },
  ];
  const select = i.select;
  const table = el("ui-table", { label: i.label, columns }, rows, select ? {
    rowclick: ({ key }) => {
      const e = byKey.get(key);
      if (e) select(e);
    },
  } : undefined);
  const left = i.events.length - rows.length;
  return left > 0 ? [table, small(i.s.plural("listMore", left), true)] : [table];
}

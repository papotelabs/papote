// The Calendar's panel for the Dashboard plugin (`dashboard.panel`, `upcoming`): the events of
// today and the next days, and, when the panel is two columns wide or more (the Dashboard's
// `context.columns`, whatever the slot's size class), a small grid of this month: today's number
// in a filled pill, and a dot under each day that holds events, named "has events" for assistive
// software (the grid's own name says which day is today); one-letter weekdays in a compact slot. Picking an event (a click, or Enter on
// the row with the focus) opens the Calendar tab on its day (`?day=`); moving the focus does not.
// The Dashboard draws the frame and the title: this draws only the content. Until the first read
// ends it shows the reading state, never "Nothing in the next 7 days"; with nothing ahead, an empty
// state whose one action opens the Calendar (wiki: UI guidelines › Patterns). It reads with the backend's `list`
// and again on `changed` (a change anywhere), and when shown again (`onVisibilityChange`), in case
// the day turned; never on a timer. A read that fails is told in a toast (failures.ts), once for
// the same failure: the panel keeps the events it read, or says they are not loaded. Bundled into
// dist/views/panel.js by `pnpm build`.

import {
  ROOT_ID, ReadTeller, el, insert, navigate, onContext, onEnvironmentChange, onInit, onViewEvent, onVisibilityChange, remove, send, workspaceLink,
  type ElementNode, type MutationRecord,
} from "@papote/plugin/view";
import { addDays, firstOf, lastOf, monthGrid, monthOf, today, weekStart, type Day } from "./dates.ts";
import { TOAST, again, notLoadedPage, readEvents } from "./failures.ts";
import { byDay, CHANGED, occurrenceKey, TAB_ID, type CalendarEvent } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

/** How many days the panel looks ahead, today included. */
export const UPCOMING_DAYS = 7;
/** The most events listed; more are counted. */
export const MAX_ROWS = 8;

let s: Strings = strings("en");
let firstDay = 1;
let columns = 1;
/** The slot's size class is compact: the grid's weekdays are one letter. It never hides the grid. */
let compact = false;
let shown = false;
let reads = 0;
/** The last read that worked: the day it is, its events, and how many later ones the backend left out. */
let last: { day: Day; events: CalendarEvent[]; more: number } | null = null;
/** The last read failed with no events read before: their place says they are not loaded. */
let unread = false;
const eventsRead = new ReadTeller(TOAST.panelEvents);

/** The panel's width in columns, from the Dashboard's context (untrusted: anything else is 1). */
function columnsOf(context: Record<string, unknown>): number {
  const c = context.columns;
  return typeof c === "number" && Number.isInteger(c) && c >= 1 && c <= 4 ? c : 1;
}

/** "Today", "Tomorrow", or the day's short name. */
function relative(day: Day, now: Day): string {
  if (day === now) return s.t("relToday");
  if (day === addDays(now, 1)) return s.t("relTomorrow");
  return s.shortDay(day);
}

const open = (day?: Day) => navigate(workspaceLink([TAB_ID], day ? { day } : undefined));

/** A cell of the small grid: its content centred in the day's column. */
const centred = (content: ElementNode[]) => el("ui-stack", { gap: 0, align: "center" }, content);

/**
 * One day of the small grid: its number, today's in a filled pill (a shape, not a colour alone),
 * and under it, when the day holds events, a dot named for assistive software ("22", "has
 * events"). Under the number, not beside it: a seventh of a narrow panel fits two digits only.
 */
function dayCell(d: Day, now: Day, marked: ReadonlyMap<Day, unknown>): ElementNode<"ui-stack"> {
  const number = s.dayNumber(d);
  const has = marked.has(d);
  const isToday = d === now;
  const parts: ElementNode[] = [el("ui-text", { size: "small", emphasis: has ? "high" : "low" }, [isToday ? el("ui-badge", { tone: "primary" }, [number]) : number])];
  if (has) parts.push(el("ui-status-dot", { tone: "primary", label: s.t(isToday ? "panelTodayHasEvents" : "panelHasEvents") }));
  return centred(parts);
}

/** This month's small grid, named with the month and today's date; one-letter weekdays in a compact slot. */
function miniMonth(now: Day, marked: ReadonlyMap<Day, unknown>): ElementNode<"ui-stack"> {
  const month = monthOf(now);
  const heads = s.weekdays(firstDay, compact ? "narrow" : "short").map((n) => centred([el("ui-text", { size: "small", emphasis: "low" }, [n])]));
  const cells = monthGrid(month, firstDay).map((d) => (monthOf(d) === month ? dayCell(d, now, marked) : el("ui-text", { size: "small" }, [""])));
  return el("ui-stack", { gap: 1 }, [
    el("ui-text", { size: "small" }, [s.t("panelMonth", { month: s.month(month) })]),
    el("ui-grid", { columns: 7, gap: 0, fold: false, label: s.t("panelGrid", { month: s.month(month), date: s.longDay(now) }) }, [...heads, ...cells]),
  ]);
}

function upcoming(now: Day, events: CalendarEvent[]): ElementNode[] {
  const end = addDays(now, UPCOMING_DAYS - 1);
  const soon = events.filter((e) => e.date >= now && e.date <= end);
  const listed = soon.slice(0, MAX_ROWS);
  // A repeating event is listed on each of its days: a row's key is the event's and the day's.
  const byKey = new Map(listed.map((e) => [occurrenceKey(e), e]));
  const rows = listed.map((e) =>
    el("ui-list-item", { key: occurrenceKey(e), label: e.title, detail: `${relative(e.date, now)} · ${s.when(e)}` }),
  );
  // A click selects the row and Enter activates it (the arrows only move the focus): both open its day.
  const pick = ({ key }: { key: string }): void => {
    const e = byKey.get(key);
    if (e) open(e.date);
  };
  // Nothing ahead: the empty state, its one action opening the Calendar (so no link under it).
  if (rows.length === 0) {
    const openButton = el("ui-button", { tone: "primary", icon: "calendar" }, [s.t("panelOpen")], { press: () => open() });
    return [el("ui-empty", { icon: "calendar", title: s.t("panelEmpty", { days: UPCOMING_DAYS }), text: s.t("panelEmptyText") }, [openButton])];
  }
  const list = el("ui-item-list", { label: s.t("panelUpcoming"), density: "compact" }, rows, { select: pick, activate: pick });
  const out: ElementNode[] = [list];
  if (soon.length > MAX_ROWS) out.push(el("ui-text", { size: "small", emphasis: "low" }, [s.plural("more", soon.length - MAX_ROWS)]));
  out.push(el("ui-link", { href: workspaceLink([TAB_ID]) }, [s.t("panelOpen")]));
  return out;
}

function content(): ElementNode<"ui-stack"> {
  if (unread) return el("ui-stack", { gap: 2 }, [notLoadedPage(s, "eventsNotLoaded", () => void refresh(true))]);
  // Before the first read ends nothing is known: no "Nothing in the next 7 days" yet.
  const reading = s.t("reading");
  if (last === null) return el("ui-stack", { gap: 2 }, [el("ui-empty", { title: reading }, [el("ui-spinner", { label: reading })])]);
  const now = last.day;
  const parts: ElementNode[] = [];
  if (last.more > 0) parts.push(el("ui-text", { tone: "warning", size: "small" }, [s.plural("readMore", last.more)]));
  const events = last.events;
  const list = el("ui-stack", { gap: 2 }, upcoming(now, events));
  if (columns >= 2) {
    parts.push(el("ui-grid", { columns: 2, gap: 3, fold: false }, [list, miniMonth(now, byDay(events))]));
  } else {
    parts.push(list);
  }
  return el("ui-stack", { gap: 2 }, parts);
}

function draw(): void {
  const out: MutationRecord[] = shown ? [remove(ROOT_ID, 0)] : [];
  out.push(insert(ROOT_ID, 0, content()));
  shown = true;
  send(...out);
}

/** Reads this month and the days ahead, then draws. `asked`: by the person (Retry), so a failure is told again. */
async function refresh(asked = false): Promise<void> {
  const seq = ++reads;
  const now = today();
  const ahead = addDays(now, UPCOMING_DAYS - 1);
  const to = ahead > lastOf(monthOf(now)) ? ahead : lastOf(monthOf(now));
  const read = await readEvents(s, firstOf(monthOf(now)), to);
  if (seq !== reads) return;
  const failure = typeof read === "string" ? read : null;
  eventsRead.end(failure, asked, again(s, () => void refresh(true)));
  // Not read: the events read before stay, on the day it is now.
  if (typeof read !== "string") last = { day: now, events: read.events, more: read.more };
  else if (last) last = { ...last, day: now };
  unread = failure !== null && last === null;
  draw();
}

onViewEvent(CHANGED, () => refresh());
onVisibilityChange((visible) => (visible ? refresh() : undefined));

onContext((context) => {
  const next = columnsOf(context);
  if (next === columns) return;
  columns = next;
  draw();
});

// Whether the grid shows follows the Dashboard's columns alone; the size class only shortens its weekdays.
onEnvironmentChange(({ size, locale }, changed) => {
  const wasCompact = compact;
  compact = size === "compact";
  if (changed.includes("locale")) {
    s = strings(locale);
    firstDay = weekStart(locale);
  } else if (compact === wasCompact) {
    return;
  }
  draw();
});

onInit(async (context, init) => {
  s = strings(init.locale);
  firstDay = weekStart(init.locale);
  columns = columnsOf(context);
  compact = init.size === "compact";
  draw();
  await refresh();
});

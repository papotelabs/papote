// The Calendar's panel for the Dashboard plugin (`dashboard.panel`, `upcoming`): the events of
// today and the next days, and, when the panel is two columns wide or more, a small grid of this
// month with its days that hold events marked. Picking an event opens the Calendar tab on its day
// (`?day=`). The Dashboard draws the frame and the title: this draws only the content. It reads
// with the backend's `list` and again on `changed` (a change anywhere), and when shown again
// (`onVisibilityChange`), in case the day turned; never on a timer. A read that fails is told in a
// toast (failures.ts), once for the same failure: the panel keeps the events it read, or says they
// are not loaded. Bundled into dist/views/panel.js by `pnpm build`.

import {
  ROOT_ID, ReadTeller, el, insert, navigate, onContext, onEnvironmentChange, onInit, onViewEvent, onVisibilityChange, remove, send, workspaceLink,
  type ElementNode, type MutationRecord,
} from "@papote/plugin/view";
import { addDays, firstOf, lastOf, monthGrid, monthOf, today, weekStart, type Day } from "./dates.ts";
import { TOAST, again, notLoaded, readEvents } from "./failures.ts";
import { byDay, CHANGED, occurrenceKey, TAB_ID, type CalendarEvent } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

/** How many days the panel looks ahead, today included. */
export const UPCOMING_DAYS = 7;
/** The most events listed; more are counted. */
export const MAX_ROWS = 8;

let s: Strings = strings("en");
let firstDay = 1;
let columns = 1;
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

/** This month's small grid: day numbers, today in the accent, days with events strong. */
function miniMonth(now: Day, marked: ReadonlyMap<Day, unknown>): ElementNode<"ui-stack"> {
  const month = monthOf(now);
  const heads = s.weekdays(firstDay).map((n) => el("ui-text", { size: "small", emphasis: "low" }, [n]));
  const cells = monthGrid(month, firstDay).map((d) => {
    if (monthOf(d) !== month) return el("ui-text", { size: "small" }, [""]);
    const look: { size: "small"; tone?: "primary"; emphasis?: "high" | "low" } = { size: "small" };
    if (d === now) look.tone = "primary";
    look.emphasis = marked.has(d) ? "high" : "low";
    return el("ui-text", look, [s.dayNumber(d)]);
  });
  return el("ui-stack", { gap: 1 }, [
    el("ui-text", { size: "small" }, [s.t("panelMonth", { month: s.month(month) })]),
    el("ui-grid", { columns: 7, gap: 0, fold: false, label: s.t("grid", { month: s.month(month) }) }, [...heads, ...cells]),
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
  const list = el("ui-item-list", { label: s.t("panelUpcoming"), density: "compact", empty: s.t("panelEmpty", { days: UPCOMING_DAYS }) }, rows, {
    select: ({ key }) => {
      const e = byKey.get(key);
      if (e) open(e.date);
    },
  });
  const out: ElementNode[] = [list];
  if (soon.length > MAX_ROWS) out.push(el("ui-text", { size: "small", emphasis: "low" }, [s.plural("more", soon.length - MAX_ROWS)]));
  return out;
}

function content(): ElementNode<"ui-stack"> {
  const link = el("ui-link", { href: workspaceLink([TAB_ID]) }, [s.t("panelOpen")]);
  if (unread) return el("ui-stack", { gap: 2 }, [notLoaded(s, "eventsNotLoaded", () => void refresh(true)), link]);
  const now = last?.day ?? today();
  const parts: ElementNode[] = [];
  if (last && last.more > 0) parts.push(el("ui-text", { tone: "warning", size: "small" }, [s.plural("readMore", last.more)]));
  const events = last?.events ?? [];
  const list = el("ui-stack", { gap: 2 }, [...upcoming(now, events), link]);
  if (columns >= 2 && !compact) {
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

onEnvironmentChange(({ size, locale }, changed) => {
  const wasCompact = compact;
  compact = size === "compact";
  if (changed.includes("locale")) {
    s = strings(locale);
    firstDay = weekStart(locale);
    draw();
  } else if (compact !== wasCompact) {
    draw();
  }
});

onInit(async (context, init) => {
  s = strings(init.locale);
  firstDay = weekStart(init.locale);
  columns = columnsOf(context);
  compact = init.size === "compact";
  draw();
  await refresh();
});

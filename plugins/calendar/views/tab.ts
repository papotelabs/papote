// The Calendar tab. The shell runs it in a Web Worker: it builds a tree of Papote's `ui-*`
// components and hears back the person's presses. A page header (the month or week shown, and
// Previous, Today, Next and Add event), then the month grid or the picked day's week, each with
// the picked day's events under it, or the agenda: the month's events in one list. Each event has
// Edit and Delete; the form and the confirmation are dialogs (eventForm.ts). The events come from
// the backend (`list`, a repeating event once per day it falls on), which reads
// `.papote/calendar/events.json`; after any change, the tab's or the Assistant's, the backend
// sends `changed` and the tab reads again. A read that fails is told in a toast (failures.ts): the
// tab keeps the events it read of those weeks, or says they are not loaded. The picked day and the
// view are in the tab's address (`?day=2026-12-19&view=week`), so the Dashboard panel opens the
// tab on a day. The event form left open comes back with what was typed in it (kept.ts). Bundled
// into dist/views/tab.js by `pnpm build`.

import {
  ROOT_ID, ReadTeller, el, insert, navigate, onContext, onEnvironmentChange, onInit, onViewEvent, remove, send, setProp,
  type ElementNode, type MutationRecord, type ToolbarItem,
} from "@papote/plugin/view";
import { addDays, addMonths, isDay, monthGrid as gridDays, monthOf, pageDay, sameDayIn, today, weekOf, weekStart, type Day } from "./dates.ts";
import { confirmRemove, dialogShown, forgetDialog, openForm, type DialogHost } from "./eventForm.ts";
import { TOAST, again, notLoadedPage, readEvents } from "./failures.ts";
import { kept } from "./kept.ts";
import { byDay, CHANGED, type CalendarEvent } from "./model.ts";
import { eventList, monthGrid, weekGrid } from "./month.ts";
import { strings, type Strings } from "./strings.ts";

const MODES = ["month", "week", "agenda"] as const;
type Mode = (typeof MODES)[number];
const isMode = (v: unknown): v is Mode => typeof v === "string" && (MODES as readonly string[]).includes(v);

let s: Strings = strings("en");
let firstDay = 1;
let compact = false;
let selected: Day = today();
let mode: Mode = "month";
let events: CalendarEvent[] = [];
/** How many later events of the weeks read the backend left out of `events`. */
let more = 0;
/** The weeks `events` are the events of (`from|to`); null when none were read. */
let held: string | null = null;
/** The weeks last asked for: a read of other weeks is another read, its failure told as a new one. */
let wanted: string | null = null;
/** The last read failed with no events of its weeks read before: the page says they are not loaded. */
let unread = false;
/** Each read's number: an answer that is not the latest one is dropped. */
let reads = 0;
/**
 * The day Page Up or Page Down picked in another month, until the grid is drawn again: the grid of
 * that month comes once its events are read, and until then the focused cell still sends its old
 * key, so the next Page steps from here. Gone at the next redraw (read or failed) and at a move by
 * other means (the header, a click, the view, the address).
 */
let paged: Day | null = null;
let page: ReturnType<typeof build> | null = null;
const eventsRead = new ReadTeller(TOAST.events);

const month = () => monthOf(selected);
const week = () => weekOf(selected, firstDay);

/** What the header says is shown: the month, or the week's days. */
function meta(): string {
  const days = week();
  return mode === "week" ? s.dayRange(days[0] as Day, days[6] as Day) : s.month(month());
}

function toolbarItems(): ToolbarItem[] {
  const byWeek = mode === "week";
  return [
    { key: "previous", label: s.t(byWeek ? "previousWeek" : "previous"), icon: "chevron-left", iconOnly: true },
    { key: "today", label: s.t("today") },
    { key: "next", label: s.t(byWeek ? "nextWeek" : "next"), icon: "chevron-right", iconOnly: true },
    { key: "add", label: s.t("add"), icon: "plus", tone: "primary" },
  ];
}

function build() {
  const toolbar = el("ui-page-toolbar", { label: s.t("actions"), overflowLabel: s.t("moreActions"), items: toolbarItems() }, [], {
    press: ({ key }) => toolbarPress(key),
  });
  const header = el("ui-page-header", { title: s.t("title"), icon: "calendar", meta: meta() }, [toolbar]);
  // Until the first read ends: the reading state, in the place the events take.
  const reading = s.t("reading");
  const body = el("ui-stack", { gap: 3, pad: 3 }, [el("ui-empty", { title: reading }, [el("ui-spinner", { label: reading })])]);
  const dialogs: DialogHost = el("ui-stack", { gap: 0 });
  const root = el("ui-stack", { gap: 0 }, [header, body, dialogs]);
  return { root, header, toolbar, body, dialogs };
}

/** Builds the page in the current words, in place of the one shown. */
function drawPage(): MutationRecord[] {
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  // The dialog shown went with the old page.
  forgetDialog();
  page = build();
  out.push(insert(ROOT_ID, 0, page.root));
  return out;
}

function modeSwitch(): ElementNode<"ui-segmented"> {
  const options = [
    { value: "month", label: s.t("modeMonth") },
    { value: "week", label: s.t("modeWeek") },
    { value: "agenda", label: s.t("modeAgenda") },
  ];
  return el("ui-segmented", { value: mode, label: s.t("mode"), options }, [], {
    change: ({ value }) => {
      if (isMode(value)) go(selected, value);
    },
  });
}

/** A list of events and, when it does not show them all, how many it leaves out. */
function list(items: CalendarEvent[], label: string, empty: string, withDay: boolean): ElementNode[] {
  const dialogs = page?.dialogs;
  return eventList({
    s,
    label,
    empty,
    events: items,
    withDay,
    compact,
    edit: (e) => dialogs && openForm(s, dialogs, e.date, e),
    remove: (e) => dialogs && confirmRemove(s, dialogs, e),
    select: withDay ? (e) => go(e.date, mode) : undefined,
  });
}

/** What the body shows now. */
function content(): ElementNode<"ui-stack"> {
  if (unread) return el("ui-stack", { gap: 3 }, [notLoadedPage(s, "eventsNotLoaded", () => void load(true))]);
  const now = today();
  const days = gridDays(month(), firstDay);
  const inGrid = byDay(events);
  const parts: ElementNode[] = [];
  if (more > 0) parts.push(el("ui-text", { tone: "warning" }, [s.plural("readMore", more)]));
  parts.push(modeSwitch());
  if (mode !== "agenda") {
    const pick = (d: Day) => go(d, mode);
    const input = { s, today: now, selected, events: inGrid, compact, pick, page: turnPage };
    parts.push(mode === "month" ? monthGrid({ ...input, month: month(), days, firstDay }) : weekGrid({ ...input, days: week() }));
    const date = s.longDay(selected);
    parts.push(el("ui-heading", { level: 3 }, [date]));
    parts.push(...list(inGrid.get(selected) ?? [], s.t("dayListLabel", { date }), s.t("dayEmpty"), false));
  } else {
    const name = s.month(month());
    const inMonth = events.filter((e) => monthOf(e.date) === month());
    parts.push(...list(inMonth, s.t("agendaLabel", { month: name }), s.t("agendaEmpty", { month: name }), true));
  }
  return el("ui-stack", { gap: 3 }, parts);
}

/** Draws the body again from the state. */
function draw(): void {
  const p = page;
  if (!p) return;
  // The grid drawn now is the picked day's: its focused cell sends that key.
  paged = null;
  // The body always holds one node: the reading state at first, then the content.
  send(remove(p.body, 0), insert(p.body, 0, content()), setProp(p.header, "meta", meta()), setProp(p.toolbar, "items", toolbarItems()));
}

/** Reads the events of the grid's weeks, then draws. `asked`: by the person (Retry), so a failure is told again. */
async function load(asked = false): Promise<void> {
  const seq = ++reads;
  const days = gridDays(month(), firstDay);
  const weeks = `${days[0]}|${days[days.length - 1]}`;
  if (weeks !== wanted) {
    wanted = weeks;
    eventsRead.forget();
  }
  const read = await readEvents(s, days[0], days[days.length - 1]);
  if (seq !== reads) return;
  const failure = typeof read === "string" ? read : null;
  eventsRead.end(failure, asked, again(s, () => void load(true)));
  if (typeof read !== "string") {
    events = read.events;
    more = read.more;
    held = weeks;
  } else if (held !== weeks) {
    // The events held are other weeks': these are not loaded. Those of these weeks stay.
    events = [];
    more = 0;
    held = null;
  }
  unread = failure !== null && held === null;
  draw();
  if (typeof read !== "string") reopenForm();
}

/**
 * The event form left open (kept.ts), shown again once the events are read: for the event it edits
 * when that day of it is still there, else dropped. A form shown stays as it is.
 */
function reopenForm(): void {
  const left = kept().form.get();
  if (!left || !page || dialogShown()) return;
  const which = left.event;
  const event = which ? events.find((e) => e.id === which.id && e.date === which.date) : undefined;
  if (which && !event) kept().form.clear();
  else openForm(s, page.dialogs, left.day, event, left);
}

/** Picks `day` in `view`: the address follows, and the events are read again for another month. */
function go(day: Day, view: Mode): void {
  paged = null;
  const before = month();
  const changed = day !== selected || view !== mode;
  selected = day;
  mode = view;
  if (changed) navigate({ query: view === "month" ? { day } : { day, view }, replace: true });
  if (month() === before) draw();
  else void load();
}

function toolbarPress(key: string): void {
  if (key === "previous" || key === "next") {
    const step = key === "next" ? 1 : -1;
    go(mode === "week" ? addDays(selected, 7 * step) : sameDayIn(selected, addMonths(month(), step)), mode);
  } else if (key === "today") go(today(), mode);
  else if (key === "add" && page) openForm(s, page.dialogs, selected);
}

/**
 * Page Up or Page Down on a day of the grid: picks the day a month away (a year with Shift) in the
 * month, a week away (a month with Shift) in the week, from the focused day `key`, which the arrows
 * may have moved off the picked one; or from the day a Page before it picked, while that month's
 * grid is not drawn yet. The grid's focus follows `rovingKey`, the picked day.
 */
function turnPage(key: string, step: -1 | 1, shift: boolean): void {
  const from = paged ?? (isDay(key) ? key : selected);
  const to = pageDay(from, step, shift, mode === "week");
  const before = month();
  go(to, mode);
  // Another month: its grid is drawn once its events are read.
  if (month() !== before) paged = to;
}

/** The day and view the address asks for; today and the month grid when it asks for none. */
function readAddress(context: Record<string, unknown>): { day: Day; view: Mode } {
  const query = (typeof context.query === "object" && context.query !== null ? context.query : {}) as Record<string, unknown>;
  const day = typeof query.day === "string" && isDay(query.day) ? query.day : null;
  return { day: day ?? (selected || today()), view: isMode(query.view) ? query.view : "month" };
}

// A change here, in another view or by the Assistant: read again.
onViewEvent(CHANGED, () => load());

// The address moved (the Dashboard panel opened a day, Back, Forward).
onContext((context) => {
  const { day, view } = readAddress(context);
  if (day === selected && view === mode) return;
  paged = null;
  const before = month();
  selected = day;
  mode = view;
  if (month() === before) draw();
  else void load();
});

onEnvironmentChange(({ size, locale }, changed) => {
  const wasCompact = compact;
  compact = size === "compact";
  if (changed.includes("locale")) {
    s = strings(locale);
    firstDay = weekStart(locale);
    send(...drawPage());
    void load();
  } else if (wasCompact !== compact) {
    draw();
  }
});

onInit(async (context, init) => {
  s = strings(init.locale);
  firstDay = weekStart(init.locale);
  compact = init.size === "compact";
  const address = readAddress(context);
  selected = address.day;
  mode = address.view;
  // The form left open comes back with the events, before anything is drawn from a default.
  await kept().kept.load();
  send(...drawPage());
  await load();
});

// The Calendar tab. The shell runs it in a Web Worker: it builds a tree of Papote's `ui-*`
// components and hears back the person's presses. A page header (the month or week shown, and
// Previous, Today, Next and Add event), then the month grid or the picked day's week, each with
// the picked day's events under it, or the agenda: the month's events in one list. Each event has
// Edit and Delete; the form and the confirmation are dialogs (eventForm.ts). The events come from
// the backend (`list`, a repeating event once per day it falls on), which reads
// `.papote/calendar/events.json`; after any change, the tab's or the Assistant's, the backend
// sends `changed` and the tab reads again. The picked day and the view are in the tab's address
// (`?day=2026-12-19&view=week`), so the Dashboard panel opens the tab on a day.
// Bundled into dist/views/tab.js by `pnpm build`.

import {
  ROOT_ID, call, el, insert, navigate, onContext, onEnvironmentChange, onInit, onViewEvent, reason, remove, send, setProp,
  type ElementNode, type MutationRecord, type ToolbarItem,
} from "@papote/plugin/view";
import { addDays, addMonths, isDay, monthGrid as gridDays, monthOf, sameDayIn, today, weekOf, weekStart, type Day } from "./dates.ts";
import { confirmRemove, forgetDialog, openForm, type DialogHost } from "./eventForm.ts";
import { byDay, CHANGED, readListed, type CalendarEvent } from "./model.ts";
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
/** Why the file cannot be read, or why the last call failed. */
let problem: string | null = null;
/** Each read's number: an answer that is not the latest one is dropped. */
let reads = 0;
let page: ReturnType<typeof build> | null = null;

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
  const body = el("ui-stack", { gap: 3, pad: 3 });
  const dialogs: DialogHost = el("ui-stack", { gap: 0 });
  const root = el("ui-stack", { gap: 0 }, [header, body, dialogs]);
  return { root, header, toolbar, body, dialogs, shown: false };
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
    edit: (e) => dialogs && openForm(s, dialogs, e.date, e),
    remove: (e) => dialogs && confirmRemove(s, dialogs, e, (text) => say(text)),
    select: withDay ? (e) => go(e.date, mode) : undefined,
  });
}

/** What the body shows now. */
function content(): ElementNode<"ui-stack"> {
  const now = today();
  const days = gridDays(month(), firstDay);
  const inGrid = byDay(events);
  const parts: ElementNode[] = [];
  if (problem) parts.push(el("ui-text", { tone: "danger" }, [problem]));
  if (more > 0) parts.push(el("ui-text", { tone: "warning" }, [s.plural("readMore", more)]));
  parts.push(modeSwitch());
  if (mode !== "agenda") {
    const pick = (d: Day) => go(d, mode);
    parts.push(
      mode === "month"
        ? monthGrid({ s, month: month(), days, firstDay, today: now, selected, events: inGrid, compact, pick })
        : weekGrid({ s, days: week(), today: now, selected, events: inGrid, pick }),
    );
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
  const out: MutationRecord[] = p.shown ? [remove(p.body, 0)] : [];
  out.push(insert(p.body, 0, content()), setProp(p.header, "meta", meta()), setProp(p.toolbar, "items", toolbarItems()));
  p.shown = true;
  send(...out);
}

function say(text: string): void {
  problem = text;
  draw();
}

/** Reads the events of the grid's weeks, then draws. */
async function load(): Promise<void> {
  const seq = ++reads;
  const days = gridDays(month(), firstDay);
  try {
    const answer = readListed(await call<unknown>("list", { from: days[0], to: days[days.length - 1] }));
    if (seq !== reads) return;
    if (!answer) throw new Error(s.t("backendOther"));
    events = answer.events;
    more = answer.more;
    problem = answer.problem === null ? null : s.t("unreadable", { file: ".papote/calendar/events.json", reason: answer.problem });
  } catch (error) {
    if (seq !== reads) return;
    events = [];
    more = 0;
    problem = s.t("readFailed", { reason: reason(error) });
  }
  draw();
}

/** Picks `day` in `view`: the address follows, and the events are read again for another month. */
function go(day: Day, view: Mode): void {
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
  send(...drawPage());
  await load();
});

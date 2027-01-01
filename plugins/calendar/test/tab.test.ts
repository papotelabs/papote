// The Calendar tab (views/tab.ts, month.ts, eventForm.ts) against a stand-in shell and backend:
// the month grid, moving between months, the agenda, the address, and adding, editing and
// deleting events through the dialogs. Today is Saturday 19 December 2026 (the clock is set; the
// timers are real, so the shell's messages flow). What it does when a read fails:
// test/failures.test.ts.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { addDays } from "../views/dates.ts";
import type { CalendarEvent } from "../views/model.ts";
import { WEEK_ROWS } from "../views/month.ts";
import { FakeBackend } from "./backend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadTab.ts";

const SLOT = "shell.tab";
const ctx = (query: Record<string, string> = {}) => ({ tab: "calendar", path: [], query });
const EVENTS: CalendarEvent[] = [
  { id: "a", title: "Market", date: "2026-12-19" },
  { id: "b", title: "Dentist", date: "2026-12-19", start: "09:00", end: "09:30", note: "Bring the card" },
  { id: "c", title: "Holiday", date: "2026-12-25" },
  { id: "d", title: "New year", date: "2027-01-01" },
];

let shell: FakeShell;
let backend: FakeBackend;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 11, 19, 10, 0));
});
afterEach(() => vi.useRealTimers());

async function start(query: Record<string, string> = {}, size = "regular", events = EVENTS): Promise<void> {
  backend = new FakeBackend(events.map((e) => ({ ...e })));
  shell = new FakeShell(backend.handlers());
  backend.shell = shell;
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(SLOT, ctx(query), size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(node: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(node, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const toolbar = (key: string) => act(shell.one("ui-page-toolbar"), "press", { key });
const day = (prefix: string) => shell.find("ui-button", (n) => String(n.props.label).startsWith(prefix));
const field = (label: string) => shell.find("ui-text-field", (n) => n.props.label === label);
const rows = () => shell.titles();
/** The grid of the days (the month's weekday names are a grid of their own, before it). */
const days = () => shell.all("ui-grid").at(-1) as Node;
const lastList = () => shell.calls.filter((c) => c.handler === "list").at(-1)?.args;
/** The header's subtitle, Intl's thin spaces as plain ones. */
const meta = () => String(shell.one("ui-page-header").props.meta).replace(/\s/gu, " ");
const gridDays = (from: string, n: number) => Array.from({ length: n }, (_, i) => addDays(from, i));

describe("the month", () => {
  it("draws this month's weeks from the locale's first day, today's events listed under the grid", async () => {
    await start();
    expect(lastList()).toEqual({ from: "2026-11-29", to: "2027-01-02" });
    expect(shell.one("ui-page-header").props.meta).toBe("December 2026");
    const [heads, grid] = shell.all("ui-grid") as [Node, Node];
    expect(heads.children).toHaveLength(7);
    // Rows of one fixed height whatever a day holds; the days one Tab stop, on the picked day.
    expect(grid.props).toMatchObject({ columns: 7, fold: false, fixedRows: true, roving: true, rovingKey: "2026-12-19" });
    expect(grid.children.map((id) => shell.nodes.get(id)?.props)).toEqual(gridDays("2026-11-29", 35).map((key) => ({ key, rows: 1 })));
    expect(shell.textOf(shell.all("ui-text")[0] as Node)).toBe("Sun");
    const todayButton = day("Saturday, December 19, 2026");
    // Today, picked: the filled button.
    expect(todayButton.props).toMatchObject({ label: "Saturday, December 19, 2026, today, 2 events", tone: "primary" });
    expect(todayButton.props.emphasis).toBeUndefined();
    expect(day("Sunday, November 29, 2026").props).toMatchObject({ emphasis: "low" });
    expect(day("Sunday, November 29, 2026").props.tone).toBeUndefined();
    expect(shell.text()).toContain("9:00 AM Dentist");
    expect(rows()).toEqual(["Market", "Dentist"]);
    // One row an event: its time, its title over its note, then Edit and Delete.
    expect(shell.one("ui-table").props.columns).toEqual([{ label: "Time" }, { label: "Event" }, { label: "Actions", align: "end" }]);
    expect(shell.rowText("Dentist")).toBe("9:00 – 9:30 AM Dentist Bring the card");
    expect(shell.rowText("Market")).toBe("All day Market");
  });

  it("picks a day, and the address follows", async () => {
    await start();
    await act(day("Friday, December 25, 2026"), "press");
    expect(shell.navigations.at(-1)).toBe(JSON.stringify({ day: "2026-12-25" }));
    expect(rows()).toEqual(["Holiday"]);
    expect(shell.one("ui-heading").props).toMatchObject({ level: 3 });
    expect(shell.text()).toContain("Friday, December 25, 2026");
    await act(day("Monday, December 21, 2026"), "press");
    expect(day("Monday, December 21, 2026").props.tone).toBe("primary");
    expect(days().props.rovingKey).toBe("2026-12-21");
    expect(shell.one("ui-empty").props).toEqual({ icon: "calendar", title: "No event on this day", text: "Events added with Add event, or by the Assistant, show here." });
    expect(shell.all("ui-table")).toEqual([]);
  });

  it("moves between months and back to today", async () => {
    await start();
    await toolbar("next");
    expect(shell.one("ui-page-header").props.meta).toBe("January 2027");
    expect(lastList()).toEqual({ from: "2026-12-27", to: "2027-02-06" });
    expect(shell.navigations.at(-1)).toBe(JSON.stringify({ day: "2027-01-19" }));
    await toolbar("previous");
    await toolbar("previous");
    expect(shell.one("ui-page-header").props.meta).toBe("November 2026");
    await toolbar("today");
    expect(shell.one("ui-page-header").props.meta).toBe("December 2026");
    expect(rows()).toEqual(["Market", "Dentist"]);
  });

  it("draws a day's events inside its one light frame, with its number", async () => {
    await start();
    const cells = shell.all("ui-panel");
    // The 31 days of December framed; the days of November and January not.
    expect(cells).toHaveLength(31);
    // Each frame is the whole of its grid cell.
    const inCells = days().children.flatMap((id) => shell.nodes.get(id)?.children ?? []);
    expect(cells.every((c) => inCells.includes(c.id))).toBe(true);
    const dentist = cells.filter((c) => shell.text(c).includes("9:00 AM Dentist"));
    expect(dentist).toHaveLength(1);
    expect(shell.text(dentist[0] as Node)).toMatch(/^19/);
    expect(shell.text(dentist[0] as Node)).toContain("Market");
    // The frame is the day's only border: the day buttons draw none (low), but the picked day's.
    const buttons = shell.all("ui-button");
    expect(buttons).toHaveLength(35);
    expect(buttons.filter((b) => b.props.emphasis !== "low").map((b) => b.props.label)).toEqual(["Saturday, December 19, 2026, today, 2 events"]);
    await act(day("Friday, December 25, 2026"), "press");
    // Today, not picked: its number in the accent colour, no border.
    expect(day("Saturday, December 19, 2026").props).toMatchObject({ emphasis: "low", tone: "primary" });
    expect(day("Friday, December 25, 2026").props).toMatchObject({ tone: "primary" });
    expect(day("Friday, December 25, 2026").props.emphasis).toBeUndefined();
  });

  it("shows more than two events of a day as one title and a count, so the day fits its row", async () => {
    const many = Array.from({ length: 5 }, (_, i) => ({ id: `m${i}`, title: `E${i}`, date: "2026-12-10" }));
    await start({}, "regular", many);
    expect(shell.text(shell.find("ui-panel", (n) => shell.text(n).startsWith("10 ")))).toBe("10 E0 +4 more");
  });

  it("marks days with dots instead of titles when narrow, one line in every day so the weeks stay even", async () => {
    await start({}, "compact");
    expect(shell.text()).not.toContain("9:00 AM Dentist");
    expect(shell.text()).toContain("••");
    expect(days().props).toMatchObject({ fixedRows: false, roving: true });
    expect(days().children.every((id) => shell.nodes.get(id)?.props.rows === undefined)).toBe(true);
    expect(shell.all("ui-text", { tone: "primary" })).toHaveLength(35);
    shell.environment(SLOT, ctx(), "regular", "en");
    await shell.settle();
    expect(shell.text()).toContain("9:00 AM Dentist");
  });

  it("draws again in a new language, the week starting on its first day", async () => {
    await start();
    shell.environment(SLOT, ctx(), "regular", "fr-FR");
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.one("ui-page-header").props.meta).toBe("décembre 2026");
    expect(lastList()).toEqual({ from: "2026-11-30", to: "2027-01-03" });
    expect(shell.textOf(shell.all("ui-text")[0] as Node)).toBe("lun.");
  });
});

describe("the agenda and the address", () => {
  it("lists the month's events with their days; picking one moves to its day", async () => {
    await start();
    await act(shell.one("ui-segmented"), "change", { value: "agenda" });
    expect(shell.navigations.at(-1)).toBe(JSON.stringify({ day: "2026-12-19", view: "agenda" }));
    expect(shell.all("ui-grid")).toEqual([]);
    expect(rows()).toEqual(["Market", "Dentist", "Holiday"]);
    // The day is said on its first event only.
    expect(shell.one("ui-table").props.columns).toMatchObject([{ label: "Day" }, { label: "Time" }, { label: "Event" }, { label: "Actions" }]);
    expect(["Market", "Dentist", "Holiday"].map((t) => shell.rowText(t))).toEqual([
      "Sat, Dec 19 All day Market", "9:00 – 9:30 AM Dentist Bring the card", "Fri, Dec 25 All day Holiday",
    ]);
    const key = shell.all("ui-table-row")[2]?.props.key;
    await act(shell.one("ui-table"), "rowclick", { key, via: "mouse" });
    expect(shell.navigations.at(-1)).toBe(JSON.stringify({ day: "2026-12-25", view: "agenda" }));
    await act(shell.one("ui-segmented"), "change", { value: "nonsense" });
    expect(shell.all("ui-grid")).toEqual([]);
  });

  it("opens on the day and view of its address, and follows the address", async () => {
    await start({ day: "2027-01-01", view: "agenda" });
    expect(shell.one("ui-page-header").props.meta).toBe("January 2027");
    expect(rows()).toEqual(["New year"]);
    shell.context(ctx({ day: "2027-01-05" }));
    await shell.settle();
    expect(shell.all("ui-grid")).toHaveLength(2);
    expect(shell.one("ui-empty").props.title).toBe("No event on this day");
    shell.context(ctx({ day: "2026-12-25" }));
    await shell.settle();
    expect(shell.one("ui-page-header").props.meta).toBe("December 2026");
    expect(rows()).toEqual(["Holiday"]);
    const calls = shell.calls.length;
    shell.context(ctx({ day: "2026-12-25" }));
    await shell.settle();
    expect(shell.calls.length).toBe(calls);
  });

  it("ignores a day in the address that is not one", async () => {
    await start({ day: "2026-02-30" });
    expect(shell.one("ui-page-header").props.meta).toBe("December 2026");
  });
});

describe("the week", () => {
  it("shows the picked day's week from the locale's first day, each day's events in order", async () => {
    const events = [...EVENTS, { id: "e", title: "Early", date: "2026-12-19", start: "07:00" }, { id: "s", title: "Sunday", date: "2026-12-13" }];
    await start({}, "regular", events);
    await act(shell.one("ui-segmented"), "change", { value: "week" });
    expect(shell.navigations.at(-1)).toBe(JSON.stringify({ day: "2026-12-19", view: "week" }));
    expect(meta()).toBe("Dec 13 – 19, 2026");
    const grid = shell.one("ui-grid");
    // Tall days side by side, every one as tall; one Tab stop on the picked day.
    expect(grid.props).toMatchObject({ columns: 7, fold: false, fixedRows: true, roving: true, rovingKey: "2026-12-19" });
    expect(grid.children.map((id) => shell.nodes.get(id)?.props.rows)).toEqual(Array(7).fill(WEEK_ROWS));
    expect(String(grid.props.label).replace(/\s/gu, " ")).toBe("Days of the week Dec 13 – 19, 2026");
    // A day's name holds the text its button shows.
    expect(day("Sat, Dec 19").props.label).toBe("Sat, Dec 19, today, 3 events");
    const cells = shell.all("ui-panel");
    expect(cells.map((c) => shell.text(c).slice(0, 10))).toEqual([
      "Sun, Dec 1", "Mon, Dec 1", "Tue, Dec 1", "Wed, Dec 1", "Thu, Dec 1", "Fri, Dec 1", "Sat, Dec 1",
    ]);
    // All-day first, then by start time; no "+N more" for so few (test/limits.test.ts has the many).
    expect(shell.text(cells[6] as Node)).toBe("Sat, Dec 19 Market 7:00 AM Early 9:00 AM Dentist");
    expect(shell.text(cells[0] as Node)).toContain("Sunday");
    expect(rows()).toEqual(["Market", "Early", "Dentist"]);
  });

  it("moves by week, across months, and keeps the view in the address", async () => {
    await start({ day: "2026-12-25", view: "week" });
    expect(shell.find("ui-page-toolbar").props.items).toMatchObject([{ label: "Previous week" }, {}, { label: "Next week" }, {}]);
    expect(rows()).toEqual(["Holiday"]);
    await toolbar("next");
    expect(shell.navigations.at(-1)).toBe(JSON.stringify({ day: "2027-01-01", view: "week" }));
    expect(meta()).toBe("Dec 27, 2026 – Jan 2, 2027");
    expect(lastList()).toEqual({ from: "2026-12-27", to: "2027-02-06" });
    expect(rows()).toEqual(["New year"]);
    await toolbar("previous");
    await toolbar("previous");
    expect(meta()).toBe("Dec 13 – 19, 2026");
    await act(day("Mon, Dec 14"), "press");
    expect(shell.navigations.at(-1)).toBe(JSON.stringify({ day: "2026-12-14", view: "week" }));
    await act(shell.one("ui-segmented"), "change", { value: "month" });
    expect(shell.find("ui-page-toolbar").props.items).toMatchObject([{ label: "Previous month" }, {}, { label: "Next month" }, {}]);
    expect(shell.one("ui-page-header").props.meta).toBe("December 2026");
  });

  it("folds to one day a row in a compact slot, each day as tall as its events", async () => {
    await start({ view: "week" }, "compact");
    expect(shell.one("ui-grid").props).toMatchObject({ fold: true, fixedRows: false, roving: true });
    expect(shell.one("ui-grid").children.every((id) => shell.nodes.get(id)?.props.rows === undefined)).toBe(true);
  });

  it("lists events in one column when narrow, the day and time over the title", async () => {
    const note = "n".repeat(300);
    await start({ view: "agenda" }, "compact", [
      { id: "a", title: "First", date: "2026-12-16", start: "09:00", note },
      { id: "b", title: "Second", date: "2026-12-16", start: "10:00" },
    ]);
    expect(shell.one("ui-table").props.columns).toEqual([{ label: "Event" }, { label: "Actions", align: "end" }]);
    // The day once, on the first of its rows; a long note cut in the list.
    expect(shell.rowText("First")).toBe(`Wed, Dec 16 · 9:00 AM First ${"n".repeat(159)}…`);
    expect(shell.rowText("Second")).toBe("10:00 AM Second");
  });

  it("wraps long titles, cut at 48 characters, and counts what its day cannot hold", async () => {
    const long = Array.from({ length: 6 }, (_, i) => ({ id: `l${i}`, title: `${i} ${"word ".repeat(20)}`, date: "2026-12-16", start: "08:00" }));
    await start({ view: "week" }, "regular", long);
    const cell = shell.find("ui-panel", (n) => shell.text(n).startsWith("Wed"));
    // Five lines an event (its time, a title of 48 characters): three fit, and a line for the count.
    const shown = long.slice(0, 3).map((e) => `8:00 AM ${e.title.slice(0, 47)}…`);
    expect(shell.text(cell)).toBe(`Wed, Dec 16 ${shown.join(" ")} +3 more`);
  });
});

describe("the tab before its first read ends", () => {
  it("says it is reading the events, then draws them in its place", async () => {
    backend = new FakeBackend(EVENTS.map((e) => ({ ...e })));
    const handlers = backend.handlers();
    let answer = (): void => undefined;
    const list: typeof handlers.list = (args) => new Promise((resolve) => {
      answer = () => resolve(handlers.list?.(args));
    });
    shell = new FakeShell({ ...handlers, list });
    shell.install();
    vi.resetModules();
    await import("../views/tab.ts");
    shell.init(SLOT, ctx());
    await vi.waitFor(() => expect(shell.all("ui-empty")).toHaveLength(1));
    expect(shell.one("ui-empty").props.title).toBe("Reading the events…");
    expect(shell.one("ui-spinner").props.label).toBe("Reading the events…");
    // The read ends, so the view can be stopped once the test is over.
    answer();
    await shell.settle();
    expect(shell.all("ui-spinner")).toEqual([]);
  });
});

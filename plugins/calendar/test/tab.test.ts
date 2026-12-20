// The Calendar tab (views/tab.ts, month.ts, eventForm.ts) against a stand-in shell and backend:
// the month grid, moving between months, the agenda, the address, and adding, editing and
// deleting events through the dialogs. Today is Saturday 19 December 2026 (the clock is set; the
// timers are real, so the shell's messages flow).

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CalendarEvent } from "../views/model.ts";
import { FakeBackend } from "./backend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";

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
const lists = () => shell.all("ui-item-list");
const rows = () => shell.all("ui-list-item").map((n) => n.props.label);
const lastList = () => shell.calls.filter((c) => c.handler === "list").at(-1)?.args;
/** The header's subtitle, Intl's thin spaces as plain ones. */
const meta = () => String(shell.one("ui-page-header").props.meta).replace(/\s/gu, " ");

describe("the month", () => {
  it("draws this month's weeks from the locale's first day, today's events listed under the grid", async () => {
    await start();
    expect(lastList()).toEqual({ from: "2026-11-29", to: "2027-01-02" });
    expect(shell.one("ui-page-header").props.meta).toBe("December 2026");
    const grid = shell.one("ui-grid");
    expect(grid.props).toMatchObject({ columns: 7, fold: false });
    expect(grid.children).toHaveLength(7 + 35);
    expect(shell.textOf(shell.all("ui-text")[0] as Node)).toBe("Sun");
    const todayButton = day("Saturday, December 19, 2026");
    // Today, picked: the filled button.
    expect(todayButton.props).toMatchObject({ label: "Saturday, December 19, 2026, today, 2 events", tone: "primary" });
    expect(todayButton.props.emphasis).toBeUndefined();
    expect(day("Sunday, November 29, 2026").props).toMatchObject({ emphasis: "low" });
    expect(day("Sunday, November 29, 2026").props.tone).toBeUndefined();
    expect(shell.text()).toContain("9:00 AM Dentist");
    expect(rows()).toEqual(["Market", "Dentist"]);
    expect(shell.find("ui-list-item", (n) => n.props.label === "Dentist").props).toMatchObject({ detail: "9:00 AM – 9:30 AM · Bring the card", icon: "clock" });
  });

  it("picks a day, and the address follows", async () => {
    await start();
    await act(day("Friday, December 25, 2026"), "press");
    expect(shell.navigations.at(-1)).toBe(JSON.stringify({ day: "2026-12-25" }));
    expect(rows()).toEqual(["Holiday"]);
    expect(shell.one("ui-heading").props).toMatchObject({ level: 3 });
    expect(shell.text()).toContain("Friday, December 25, 2026");
    await act(day("Monday, December 21, 2026"), "press");
    expect(lists()[0]?.props.empty).toBe("No event on this day.");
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
    const grid = shell.one("ui-grid");
    const cells = shell.all("ui-panel");
    // The 31 days of December framed; the days of November and January not.
    expect(cells).toHaveLength(31);
    // Each day is one framed cell of the grid: the cell grows with its titles, never spills under it.
    expect(cells.every((c) => grid.children.includes(c.id))).toBe(true);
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

  it("shows more than three events of a day as a count", async () => {
    const many = Array.from({ length: 5 }, (_, i) => ({ id: `m${i}`, title: `E${i}`, date: "2026-12-10" }));
    await start({}, "regular", many);
    expect(shell.text()).toContain("+2 more");
  });

  it("marks days with dots instead of titles when narrow", async () => {
    await start({}, "compact");
    expect(shell.text()).not.toContain("9:00 AM Dentist");
    expect(shell.text()).toContain("••");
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
    expect(shell.find("ui-list-item", (n) => n.props.label === "Holiday").props.detail).toBe("Fri, Dec 25 · All day");
    const key = shell.find("ui-list-item", (n) => n.props.label === "Holiday").props.key;
    await act(shell.one("ui-item-list"), "select", { key, selected: [key] });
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
    expect(shell.all("ui-grid")).toHaveLength(1);
    expect(lists()[0]?.props.label).toBe("Events of Tuesday, January 5, 2027");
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
    expect(grid.props).toMatchObject({ columns: 7, fold: true });
    expect(String(grid.props.label).replace(/\s/gu, " ")).toBe("Days of the week Dec 13 – 19, 2026");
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
    await act(day("Monday, December 14, 2026"), "press");
    expect(shell.navigations.at(-1)).toBe(JSON.stringify({ day: "2026-12-14", view: "week" }));
    await act(shell.one("ui-segmented"), "change", { value: "month" });
    expect(shell.find("ui-page-toolbar").props.items).toMatchObject([{ label: "Previous month" }, {}, { label: "Next month" }, {}]);
    expect(shell.one("ui-page-header").props.meta).toBe("December 2026");
  });
});

describe("reading the calendar", () => {
  it("says when the file cannot be read", async () => {
    backend = new FakeBackend();
    await start();
    backend.problem = "it is not valid JSON (line 1)";
    shell.viewEvent("changed", {});
    await shell.settle();
    expect(shell.text()).toContain(".papote/calendar/events.json cannot be read, so the Calendar leaves it as it is: it is not valid JSON (line 1)");
  });

  it("says when the backend fails or answers something else", async () => {
    await start();
    backend.failing.list = "no backend";
    shell.viewEvent("changed", {});
    await shell.settle();
    expect(shell.text()).toContain("Could not read the calendar: no backend");
    delete backend.failing.list;
    shell.handlers.list = () => ({ nothing: true });
    shell.viewEvent("changed", {});
    await shell.settle();
    expect(shell.text()).toContain("the backend answered something else");
  });
});

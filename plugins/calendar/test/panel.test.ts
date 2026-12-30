// The Calendar's Dashboard panel (views/panel.ts) against a stand-in shell and backend: the
// upcoming events, the small month grid from two columns (today in a pill, a named dot on the days
// with events), what it shows before its first read ends, and opening the tab on a day by a click
// or Enter (a read that fails: test/failures.test.ts). Today is Saturday 19 December 2026 (the
// clock is set; the timers are real).

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CalendarEvent } from "../views/model.ts";
import { FakeBackend } from "./backend.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";
import "./loadPanel.ts";

const SLOT = "dashboard.panel";
const ctx = (columns: unknown = 2) => ({ instance: "p_1", dashboard: "d_1", columns, rows: "fit", config: {} });
const EVENTS: CalendarEvent[] = [
  { id: "old", title: "Past", date: "2026-12-18" },
  { id: "a", title: "Market", date: "2026-12-19" },
  { id: "b", title: "Dentist", date: "2026-12-20", start: "09:00" },
  { id: "c", title: "Party", date: "2026-12-23", start: "19:00", end: "23:00" },
  { id: "far", title: "Holiday", date: "2026-12-26" },
  { id: "jan", title: "New year", date: "2027-01-01" },
];

let shell: FakeShell;
let backend: FakeBackend;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 11, 19, 10, 0));
});
afterEach(() => vi.useRealTimers());

function stand(events: CalendarEvent[]): void {
  backend = new FakeBackend(events.map((e) => ({ ...e })));
  shell = new FakeShell(backend.handlers());
  backend.shell = shell;
  shell.install();
  vi.resetModules();
}

async function start(columns: unknown = 2, size = "regular", events = EVENTS): Promise<void> {
  stand(events);
  await import("../views/panel.ts");
  shell.init(SLOT, ctx(columns), size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(node: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(node, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const rows = () => shell.all("ui-list-item").map((n) => `${String(n.props.label)} | ${String(n.props.detail)}`.replace(/\s/gu, " "));
/** The small grid's days with events: each dot's day and name. */
const dots = () => shell.all("ui-stack").flatMap((cell) => {
  const dot = cell.children.map((c) => shell.nodes.get(c)).find((c) => c?.tag === "ui-status-dot");
  return dot ? [`${shell.textOf(cell).trim()}: ${String(dot.props.label)}`] : [];
});
/** The small grid's weekday names. */
const weekdays = () => (shell.all("ui-grid", { columns: 7 })[0]?.children ?? []).slice(0, 7).map((id) => shell.textOf(shell.nodes.get(id) as Node));

describe("the Upcoming events panel", () => {
  it("lists today's and the next six days' events, and this month's grid when wide", async () => {
    await start();
    expect(shell.calls.at(-1)).toEqual({ handler: "list", args: { from: "2026-12-01", to: "2026-12-31" } });
    expect(rows()).toEqual(["Market | Today · All day", "Dentist | Tomorrow · 9:00 AM", "Party | Wed, Dec 23 · 7:00 – 11:00 PM"]);
    const grids = shell.all("ui-grid");
    expect(grids.map((g) => g.props.columns)).toEqual([2, 7]);
    expect(shell.text()).toContain("December 2026");
    const link = shell.one("ui-link");
    expect(link.props.href).toBe("papote:calendar");
    expect(shell.textOf(link)).toBe("Open Calendar");
  });

  it("marks today by a shape and names it, and names the days with events", async () => {
    await start();
    // Today's number is in a filled pill, the only one: more than a colour.
    const today = shell.one("ui-badge");
    expect(shell.textOf(today)).toBe("19");
    expect(today.props.tone).toBe("primary");
    // The grid says which day is today; each day with events has a dot under its number that says so.
    expect(String(shell.all("ui-grid")[1]?.props.label)).toBe("Days of December 2026, today Saturday, December 19, 2026");
    expect(dots()).toEqual(["18: has events", "19: today, has events", "20: has events", "23: has events", "26: has events"]);
    expect(shell.all("ui-status-dot").every((d) => d.props.tone === "primary")).toBe(true);
    // A day with events is strong, one without is quiet.
    const day = (n: string) => shell.find("ui-text", (t) => shell.textOf(t).trim() === n && t.props.size === "small");
    expect(day("20").props.emphasis).toBe("high");
    expect(day("21").props.emphasis).toBe("low");
  });

  it("opens the Calendar tab on the day of the event clicked, or activated with Enter", async () => {
    await start();
    const list = () => shell.one("ui-item-list");
    const key = (title: string) => shell.find("ui-list-item", (n) => n.props.label === title).props.key;
    shell.event(list(), "select", { key: key("Party"), selected: [key("Party")] });
    await shell.settle();
    expect(shell.navigations).toEqual(["papote:calendar?day=2026-12-23"]);
    // Enter (or a double-click) on the row with the focus; the arrows only move the focus and send nothing.
    shell.event(list(), "activate", { key: key("Dentist") });
    await shell.settle();
    expect(shell.navigations).toEqual(["papote:calendar?day=2026-12-23", "papote:calendar?day=2026-12-20"]);
    shell.event(list(), "select", { key: "gone", selected: ["gone"] });
    shell.event(list(), "activate", { key: "gone" });
    await shell.settle();
    expect(shell.navigations).toHaveLength(2);
  });

  it("is a list alone at one column, and shows the grid from two at any size class", async () => {
    await start(1);
    expect(shell.all("ui-grid")).toEqual([]);
    shell.context(ctx(3));
    await shell.settle();
    expect(shell.all("ui-grid")).toHaveLength(2);
    expect(weekdays()).toEqual(["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]);
    shell.context(ctx(3));
    await shell.settle();
    shell.context(ctx("junk"));
    await shell.settle();
    expect(shell.all("ui-grid")).toEqual([]);
    // A Half panel is a compact slot: the Dashboard's columns decide, not the size class, which
    // only makes the weekdays one letter, for a seventh of a narrow panel.
    await start(2, "compact");
    expect(shell.all("ui-grid")).toHaveLength(2);
    expect(weekdays()).toEqual(["S", "M", "T", "W", "T", "F", "S"]);
    shell.environment(SLOT, ctx(2), "regular", "en");
    await shell.settle();
    expect(shell.all("ui-grid")).toHaveLength(2);
    expect(weekdays()[1]).toBe("Mon");
    shell.environment(SLOT, ctx(2), "regular", "en");
    await shell.settle();
    expect(weekdays()[1]).toBe("Mon");
  });

  it("shows a spinner until its first read ends, never the empty sentence", async () => {
    stand([]);
    const real = shell.handlers.list as Handler;
    let answer = (): void => undefined;
    shell.handlers.list = (args) => new Promise((done) => { answer = () => done(real(args)); });
    await import("../views/panel.ts");
    shell.init(SLOT, ctx(2), "regular");
    // `settle` would wait for the read held above: wait for the read to be asked instead.
    await vi.waitFor(() => expect(shell.calls.map((c) => c.handler)).toEqual(["list"]));
    expect(shell.refused).toEqual([]);
    expect(shell.one("ui-empty").props).toEqual({ title: "Reading the events…" });
    expect(shell.one("ui-spinner").props.label).toBe("Reading the events…");
    expect(shell.all("ui-item-list")).toEqual([]);
    expect(shell.all("ui-grid")).toEqual([]);
    expect(shell.text()).not.toContain("Nothing in the next");
    answer();
    await shell.settle();
    expect(shell.all("ui-spinner")).toEqual([]);
    expect(shell.one("ui-empty").props.title).toBe("Nothing in the next 7 days");
  });

  it("reads a range past the month's end near it, and counts what it does not list", async () => {
    vi.setSystemTime(new Date(2026, 11, 28, 10, 0));
    const many = Array.from({ length: 10 }, (_, i) => ({ id: `m${i}`, title: `E${i}`, date: "2026-12-29" }));
    await start(2, "regular", many);
    expect(shell.calls.at(-1)?.args).toEqual({ from: "2026-12-01", to: "2027-01-03" });
    expect(rows()).toHaveLength(8);
    expect(shell.text()).toContain("+2 more");
  });

  it("says when nothing is planned, its one action opening the Calendar, and reads again on a change and when shown", async () => {
    await start(2, "regular", []);
    expect(shell.one("ui-empty").props).toEqual({ icon: "calendar", title: "Nothing in the next 7 days", text: "Events of today and the next days show here." });
    // The one button, primary; no second way to the Calendar beside it. The month stays beside it.
    const button = shell.one("ui-button");
    expect([button.props.tone, shell.textOf(button)]).toEqual(["primary", "Open Calendar"]);
    expect(shell.all("ui-link")).toEqual([]);
    expect(shell.all("ui-grid")).toHaveLength(2);
    await act(button, "press");
    expect(shell.navigations).toEqual(["papote:calendar"]);
    backend.events.push({ id: "n", title: "New", date: "2026-12-21" });
    shell.viewEvent("changed", {});
    await shell.settle();
    expect(rows()).toEqual(["New | Mon, Dec 21 · All day"]);
    const calls = shell.calls.length;
    shell.visibility(false);
    await shell.settle();
    expect(shell.calls.length).toBe(calls);
    shell.visibility(true);
    await shell.settle();
    expect(shell.calls.length).toBe(calls + 1);
  });

  it("redraws in a new language", async () => {
    await start();
    shell.environment(SLOT, ctx(2), "regular", "fr-FR");
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.text()).toContain("décembre 2026");
    expect((shell.all("ui-text") as Node[]).some((n) => shell.textOf(n) === "lun.")).toBe(true);
  });
});

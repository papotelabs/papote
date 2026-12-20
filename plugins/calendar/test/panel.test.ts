// The Calendar's Dashboard panel (views/panel.ts) against a stand-in shell and backend: the
// upcoming events, the small month grid when wide, opening the tab on a day, and failures.
// Today is Saturday 19 December 2026 (the clock is set; the timers are real).

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CalendarEvent } from "../views/model.ts";
import { FakeBackend } from "./backend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";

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

async function start(columns: unknown = 2, size = "regular", events = EVENTS): Promise<void> {
  backend = new FakeBackend(events.map((e) => ({ ...e })));
  shell = new FakeShell(backend.handlers());
  backend.shell = shell;
  shell.install();
  vi.resetModules();
  await import("../views/panel.ts");
  shell.init(SLOT, ctx(columns), size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const rows = () => shell.all("ui-list-item").map((n) => `${String(n.props.label)} | ${String(n.props.detail)}`);

describe("the Upcoming events panel", () => {
  it("lists today's and the next six days' events, and this month's grid when wide", async () => {
    await start();
    expect(shell.calls.at(-1)).toEqual({ handler: "list", args: { from: "2026-12-01", to: "2026-12-31" } });
    expect(rows()).toEqual(["Market | Today · All day", "Dentist | Tomorrow · 9:00 AM", "Party | Wed, Dec 23 · 7:00 PM – 11:00 PM"]);
    const grids = shell.all("ui-grid");
    expect(grids.map((g) => g.props.columns)).toEqual([2, 7]);
    const today = shell.find("ui-text", (n) => n.props.tone === "primary");
    expect(shell.textOf(today)).toBe("19");
    expect(today.props.emphasis).toBe("high");
    expect(shell.text()).toContain("December 2026");
    expect(shell.one("ui-link").props.href).toBe("papote:calendar");
  });

  it("opens the Calendar tab on the day of the event picked", async () => {
    await start();
    const key = shell.find("ui-list-item", (n) => n.props.label === "Party").props.key;
    shell.event(shell.one("ui-item-list"), "select", { key, selected: [key] });
    await shell.settle();
    expect(shell.navigations).toEqual(["papote:calendar?day=2026-12-23"]);
    shell.event(shell.one("ui-item-list"), "select", { key: "gone", selected: ["gone"] });
    await shell.settle();
    expect(shell.navigations).toHaveLength(1);
  });

  it("is a list alone when one column wide or narrow, and grows the grid when widened", async () => {
    await start(1);
    expect(shell.all("ui-grid")).toEqual([]);
    shell.context(ctx(3));
    await shell.settle();
    expect(shell.all("ui-grid")).toHaveLength(2);
    shell.context(ctx(3));
    await shell.settle();
    shell.context(ctx("junk"));
    await shell.settle();
    expect(shell.all("ui-grid")).toEqual([]);
    await start(2, "compact");
    expect(shell.all("ui-grid")).toEqual([]);
    shell.environment(SLOT, ctx(2), "regular", "en");
    await shell.settle();
    expect(shell.all("ui-grid")).toHaveLength(2);
  });

  it("reads a range past the month's end near it, and counts what it does not list", async () => {
    vi.setSystemTime(new Date(2026, 11, 28, 10, 0));
    const many = Array.from({ length: 10 }, (_, i) => ({ id: `m${i}`, title: `E${i}`, date: "2026-12-29" }));
    await start(2, "regular", many);
    expect(shell.calls.at(-1)?.args).toEqual({ from: "2026-12-01", to: "2027-01-03" });
    expect(rows()).toHaveLength(8);
    expect(shell.text()).toContain("+2 more");
  });

  it("says when nothing is planned, and reads again on a change and when shown", async () => {
    await start(2, "regular", []);
    expect(shell.one("ui-item-list").props.empty).toBe("Nothing in the next 7 days.");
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

  it("says why it cannot read, and redraws in a new language", async () => {
    await start();
    backend.problem = "it is not UTF-8 text";
    shell.viewEvent("changed", {});
    await shell.settle();
    expect(shell.text()).toContain("cannot be read, so the Calendar leaves it as it is: it is not UTF-8 text");
    backend.failing.list = "stopped";
    shell.viewEvent("changed", {});
    await shell.settle();
    expect(shell.text()).toContain("Could not read the calendar: stopped");
    shell.handlers.list = () => 42;
    shell.viewEvent("changed", {});
    await shell.settle();
    expect(shell.text()).toContain("the backend answered something else");
    shell.environment(SLOT, ctx(2), "regular", "fr-FR");
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.text()).toContain("décembre 2026");
    expect((shell.all("ui-text") as Node[]).some((n) => shell.textOf(n) === "lun.")).toBe(true);
  });
});

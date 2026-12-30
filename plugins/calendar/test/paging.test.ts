// Page Up and Page Down in the Calendar tab's grids (views/tab.ts `turnPage`, dates.ts `pageDay`):
// the grid sends `page` with the focused cell's key, and the tab picks the day a month (a year with
// Shift) away in the month, a week (a month with Shift) away in the week, the address and
// `rovingKey` following. A month's grid is drawn once its events are read: until then the focused
// cell still sends its old key, so Pages pressed meanwhile step from the day the last one picked.
// Today is Saturday 19 December 2026.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FakeBackend } from "./backend.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";

const ctx = (query: Record<string, string> = {}) => ({ tab: "calendar", path: [], query });

let shell: FakeShell;
let backend: FakeBackend;
/** While `hold` is set, each `list` waits until `release`. */
const gate = { hold: false, waiting: [] as (() => void)[] };

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 11, 19, 10, 0));
  gate.hold = false;
  gate.waiting = [];
});
afterEach(() => vi.useRealTimers());

async function start(query: Record<string, string> = {}): Promise<void> {
  backend = new FakeBackend([{ id: "a", title: "Market", date: "2026-12-19" }]);
  const handlers = backend.handlers();
  const list = handlers.list as Handler;
  handlers.list = async (args) => {
    if (gate.hold) await new Promise<void>((resolve) => gate.waiting.push(resolve));
    return list(args);
  };
  shell = new FakeShell(handlers);
  backend.shell = shell;
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init("shell.tab", ctx(query));
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The grid of the days (the month's weekday names are a grid of their own, before it). */
const days = () => shell.all("ui-grid").at(-1) as Node;
const lists = () => shell.calls.filter((c) => c.handler === "list").length;
const address = () => shell.navigations.at(-1);
const meta = () => String(shell.one("ui-page-header").props.meta).replace(/\s/gu, " ");

/** Page Down (`step` 1) or Up (-1) on the day `key` of the grid shown, then waits until all is said. */
async function page(key: string, step: -1 | 1, shift = false): Promise<void> {
  shell.event(days(), "page", { key, step, shift });
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The same while the reads are held: waits until the tab asked for the next month's events. */
async function pageHeld(key: string, step: -1 | 1): Promise<void> {
  const before = lists();
  shell.event(days(), "page", { key, step, shift: false });
  await vi.waitFor(() => expect(lists()).toBe(before + 1));
}

async function release(): Promise<void> {
  gate.hold = false;
  for (const resolve of gate.waiting.splice(0)) resolve();
  await shell.settle();
}

describe("Page Up and Page Down in the month", () => {
  it("go to the same day of the next or previous month, from the focused day, the address and the focus following", async () => {
    await start();
    await page("2026-12-19", 1);
    expect(address()).toBe(JSON.stringify({ day: "2027-01-19" }));
    expect(meta()).toBe("January 2027");
    expect(days().props.rovingKey).toBe("2027-01-19");
    // The arrows moved the focus to the 31st: a February has no 31st, so its last day.
    await page("2027-01-31", 1);
    expect(address()).toBe(JSON.stringify({ day: "2027-02-28" }));
    expect(days().props.rovingKey).toBe("2027-02-28");
    await page("2027-02-10", -1);
    expect(days().props.rovingKey).toBe("2027-01-10");
  });

  it("go a year with Shift, February 29 becoming the 28th", async () => {
    await start({ day: "2024-02-29" });
    await page("2024-02-29", 1, true);
    expect(address()).toBe(JSON.stringify({ day: "2025-02-28" }));
    expect(meta()).toBe("February 2025");
    await page("2025-02-28", -1, true);
    expect(days().props.rovingKey).toBe("2024-02-28");
  });

  it("take a key that is not a day from the picked one", async () => {
    await start();
    await page("nonsense", -1);
    expect(days().props.rovingKey).toBe("2026-11-19");
  });
});

describe("Page Up and Page Down in the week", () => {
  it("go a week, the same weekday, and a month with Shift; the view stays in the address", async () => {
    await start({ day: "2026-12-30", view: "week" });
    await page("2026-12-30", 1);
    expect(address()).toBe(JSON.stringify({ day: "2027-01-06", view: "week" }));
    expect(meta()).toBe("Jan 3 – 9, 2027");
    expect(days().props.rovingKey).toBe("2027-01-06");
    await page("2027-01-08", -1, true);
    expect(address()).toBe(JSON.stringify({ day: "2026-12-08", view: "week" }));
    expect(days().props.rovingKey).toBe("2026-12-08");
  });
});

describe("Pages pressed before the month is drawn", () => {
  it("each move a month, from the day the last one picked", async () => {
    await start();
    gate.hold = true;
    // The grid shown is still December's: each Page comes from its focused cell, the 19th.
    await pageHeld("2026-12-19", 1);
    await pageHeld("2026-12-19", 1);
    await pageHeld("2026-12-19", 1);
    expect(address()).toBe(JSON.stringify({ day: "2027-03-19" }));
    await release();
    expect(meta()).toBe("March 2027");
    expect(days().props.rovingKey).toBe("2027-03-19");
    expect(shell.calls.filter((c) => c.handler === "list").at(-1)?.args).toEqual({ from: "2027-02-28", to: "2027-04-03" });
  });

  it("step from the focused day again once the month is drawn", async () => {
    await start();
    gate.hold = true;
    await pageHeld("2026-12-19", 1);
    await release();
    // The arrows moved the focus in January's grid to the 5th.
    await page("2027-01-05", 1);
    expect(days().props.rovingKey).toBe("2027-02-05");
  });

  it("step from the focused day after a read that failed, once the month is read again", async () => {
    await start();
    backend.failing.list = "no backend";
    await page("2026-12-19", 1);
    expect(shell.all("ui-grid")).toEqual([]);
    expect(shell.one("ui-empty").props.title).toBe("Events not loaded");
    delete backend.failing.list;
    shell.pressToast("calendar-tab-events");
    await shell.settle();
    expect(days().props.rovingKey).toBe("2027-01-19");
    await page("2027-01-02", 1);
    expect(days().props.rovingKey).toBe("2027-02-02");
  });

  it("forget the day picked when the day is picked by a click, the header or the address meanwhile", async () => {
    await start();
    gate.hold = true;
    await pageHeld("2026-12-19", 1);
    // A click on December's grid, still shown: the 25th.
    shell.event(shell.find("ui-button", (n) => String(n.props.label).startsWith("Friday, December 25, 2026")), "press", null);
    await vi.waitFor(() => expect(address()).toBe(JSON.stringify({ day: "2026-12-25" })));
    await pageHeld("2026-12-25", 1);
    expect(address()).toBe(JSON.stringify({ day: "2027-01-25" }));

    shell.event(shell.one("ui-page-toolbar"), "press", { key: "previous" });
    await vi.waitFor(() => expect(address()).toBe(JSON.stringify({ day: "2026-12-25" })));
    await pageHeld("2026-12-25", -1);
    expect(address()).toBe(JSON.stringify({ day: "2026-11-25" }));

    const before = lists();
    shell.context(ctx({ day: "2027-03-02" }));
    await vi.waitFor(() => expect(lists()).toBe(before + 1));
    await pageHeld("2026-12-19", 1);
    expect(address()).toBe(JSON.stringify({ day: "2027-01-19" }));
    await release();
    expect(days().props.rovingKey).toBe("2027-01-19");
  });
});

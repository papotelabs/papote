// A calendar with more events than a view may show: the shell stops a view whose message passes
// 1,000,000 bytes or whose tree passes 20,000 nodes (shell/src/plugins/limits.ts, tree.ts), and the
// backend's `list` leaves out what would not fit its answer (`more`). The tab and the panel stay
// within those whatever the calendar holds, and say how many events they do not show.
// Today is Saturday 19 December 2026.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { addDays } from "../views/dates.ts";
import type { CalendarEvent } from "../views/model.ts";
import { MAX_LIST_BYTES, MAX_LIST_ROWS, WEEK_LINES } from "../views/month.ts";
import { FakeBackend } from "./backend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadViews.ts";

/** The shell's limits. */
const MAX_MESSAGE_BYTES = 1_000_000;
const MAX_NODES = 20_000;

let shell: FakeShell;
let backend: FakeBackend;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 11, 19, 10, 0));
});
afterEach(() => vi.useRealTimers());

async function start(view: "tab" | "panel", events: CalendarEvent[], query: Record<string, string> = {}): Promise<void> {
  backend = new FakeBackend(events);
  shell = new FakeShell(backend.handlers());
  backend.shell = shell;
  shell.install();
  vi.resetModules();
  if (view === "tab") {
    await import("../views/tab.ts");
    shell.init("shell.tab", { tab: "calendar", path: [], query });
  } else {
    await import("../views/panel.ts");
    shell.init("dashboard.panel", { instance: "p_1", dashboard: "d_1", columns: 2, rows: "fit", config: {} });
  }
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** `series` events repeating every day, listed on each of the `days` from `from` as the backend lists them. */
function daily(series: number, from: string, days: number, note?: string): CalendarEvent[] {
  const out: CalendarEvent[] = [];
  for (let d = 0; d < days; d++) {
    for (let i = 0; i < series; i++) {
      out.push({ id: `s${i}`, title: `Daily ${String(i).padStart(3, "0")}`, date: addDays(from, d), first: "2026-11-01", repeat: { every: "daily" }, ...(note === undefined ? {} : { note }) });
    }
  }
  return out;
}

/** The largest message the view sent, in bytes of JSON, as the shell counts it. */
const largestMessage = () => Math.max(...shell.messages.map((m) => Buffer.byteLength(JSON.stringify(m))));
const rows = () => shell.all("ui-table-row");

function expectWithinTheShell(): void {
  expect(largestMessage()).toBeLessThan(MAX_MESSAGE_BYTES);
  expect(shell.nodes.size).toBeLessThan(MAX_NODES);
}

describe("the tab with more events than it may show", () => {
  it("shows a week of 800 daily events as the titles a day holds and a count, its day's list cut", async () => {
    await start("tab", daily(800, "2026-12-13", 7), { view: "week" });
    expectWithinTheShell();
    const cells = shell.all("ui-panel");
    expect(cells).toHaveLength(7);
    for (const cell of cells) {
      // The day's button, its first titles (a line each, one line kept for the count), then the count of the others.
      expect(shell.text(cell).split(" Daily ")).toHaveLength(WEEK_LINES);
      expect(shell.text(cell)).toMatch(/ Daily 015 \+784 more$/u);
    }
    expect(rows()).toHaveLength(MAX_LIST_ROWS);
    expect(shell.text()).toContain("300 more events are not shown in this list.");
  });

  it("lists a month of 250 daily events as its first rows and a count", async () => {
    await start("tab", daily(250, "2026-12-01", 31), { view: "agenda" });
    expectWithinTheShell();
    expect(rows()).toHaveLength(MAX_LIST_ROWS);
    // The day is said on its first row only.
    expect(shell.text(rows()[250] as Node)).toBe("Wed, Dec 2 All day Daily 000 Every day");
    expect(shell.text(rows().at(-1) as Node)).toBe("All day Daily 249 Every day");
    expect(shell.text()).toContain("7,250 more events are not shown in this list.");
    // A row shown is still picked, edited and deleted as itself.
    const last = rows().at(-1);
    shell.event(shell.one("ui-table"), "rowclick", { key: last?.props.key, via: "key" });
    await shell.settle();
    expect(shell.navigations.at(-1)).toBe(JSON.stringify({ day: "2026-12-02", view: "agenda" }));
    expectWithinTheShell();
  });

  it("cuts a list by what its rows say, not only by their number", async () => {
    // 400 events on one day, each with the longest title and note there are, in four-byte characters.
    const note = "😀".repeat(2000);
    const events = Array.from({ length: 400 }, (_, i): CalendarEvent => ({ id: `n${i}`, title: "😀".repeat(200), date: "2026-12-19", note }));
    await start("tab", events);
    expectWithinTheShell();
    const shown = rows().length;
    // A row is its title's 800 bytes three times, its note cut at 160 characters and some: far fewer fit than the rows' own limit.
    expect(shown).toBeGreaterThan(80);
    expect(shown).toBeLessThanOrEqual(Math.floor(MAX_LIST_BYTES / 3000));
    expect(shell.text()).toContain(`${400 - shown} more events are not shown in this list.`);
    // One that fits alone is whole: no count.
    await start("tab", events.slice(0, 1));
    expect(rows()).toHaveLength(1);
    expect(shell.text()).not.toContain("not shown");
  });

  it("says how many later events the backend left out, until it reads them all", async () => {
    await start("tab", daily(2, "2026-12-13", 7));
    expect(shell.text()).not.toContain("not shown");
    backend.more = 28_600;
    shell.viewEvent("changed", {});
    await shell.settle();
    const notice = "28,600 later events are not shown: there are too many to read at once.";
    expect(shell.text()).toContain(notice);
    expect(shell.find("ui-text", (n) => shell.textOf(n) === notice).props.tone).toBe("warning");
    backend.more = 1;
    shell.viewEvent("changed", {});
    await shell.settle();
    expect(shell.text()).toContain("1 later event is not shown: there are too many to read at once.");
    // A later read that fails keeps the events read, and their count with them.
    backend.failing.list = "stopped";
    shell.viewEvent("changed", {});
    await shell.settle();
    expect(shell.told("danger")).toEqual(["Could not read the calendar: stopped"]);
    expect(shell.text()).toContain("1 later event is not shown");
    // Weeks that could not be read have left nothing out.
    shell.event(shell.one("ui-page-toolbar"), "press", { key: "next" });
    await shell.settle();
    expect(shell.one("ui-empty").props.title).toBe("Events not loaded");
    expect(shell.text()).not.toContain("not shown");
  });
});

describe("the panel with more events than it may show", () => {
  it("stays small, and says how many later events the backend left out", async () => {
    await start("panel", daily(800, "2026-12-01", 31));
    expectWithinTheShell();
    expect(shell.all("ui-list-item")).toHaveLength(8);
    expect(shell.text()).toContain("+5,592 more");
    expect(shell.text()).not.toContain("not shown");
    backend.more = 3_400;
    shell.viewEvent("changed", {});
    await shell.settle();
    expect(shell.text()).toContain("3,400 later events are not shown: there are too many to read at once.");
    // A later read that fails keeps the events read, and their count with them.
    backend.failing.list = "stopped";
    shell.viewEvent("changed", {});
    await shell.settle();
    expect(shell.told("danger")).toEqual(["Could not read the calendar: stopped"]);
    expect(shell.all("ui-list-item")).toHaveLength(8);
    expect(shell.text()).toContain("3,400 later events are not shown");
  });
});

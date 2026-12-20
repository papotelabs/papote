// What the Calendar tab and the Upcoming events panel do when something fails (views/failures.ts;
// plugin authoring guide › Failures and starts go through toasts): the failure is a danger toast
// with what failed and the backend's words (and Retry for a read), the events' place says what is
// missing in the muted colour with Retry, and nothing of it is drawn in red. A write that runs on
// says so, then how it ended, in one toast. What the dialogs refuse: test/dialogs.test.ts.
// Today is Saturday 19 December 2026.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { SLOW_MS } from "@papote/plugin/view";
import type { CalendarEvent } from "../views/model.ts";
import { FakeBackend } from "./backend.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";

const EVENTS: CalendarEvent[] = [
  { id: "a", title: "Market", date: "2026-12-19" },
  { id: "b", title: "Dentist", date: "2026-12-19", start: "09:00" },
  { id: "d", title: "New year", date: "2027-01-01" },
];

let shell: FakeShell;
let backend: FakeBackend;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 11, 19, 10, 0));
});
afterEach(() => vi.useRealTimers());

/** Starts a view over a backend holding EVENTS; `prepare` breaks the backend before the view's first read. */
async function start(view: "tab" | "panel", prepare: (b: FakeBackend, handlers: Record<string, Handler>) => void = () => {}): Promise<void> {
  backend = new FakeBackend(EVENTS.map((e) => ({ ...e })));
  const handlers = backend.handlers();
  prepare(backend, handlers);
  shell = new FakeShell(handlers);
  backend.shell = shell;
  shell.install();
  vi.resetModules();
  if (view === "tab") {
    await import("../views/tab.ts");
    shell.init("shell.tab", { tab: "calendar", path: [], query: {} });
  } else {
    await import("../views/panel.ts");
    shell.init("dashboard.panel", { instance: "p_1", dashboard: "d_1", columns: 2, rows: "fit", config: {} });
  }
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(node: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(node, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The backend's `changed`: every view reads again by itself. */
async function changed(): Promise<void> {
  shell.viewEvent("changed", {});
  await shell.settle();
}

const toolbar = (key: string) => act(shell.one("ui-page-toolbar"), "press", { key });
const rows = () => shell.all("ui-list-item").map((n) => n.props.label);
const lists = () => shell.calls.filter((c) => c.handler === "list").length;
const iconButton = (label: string) => shell.find("ui-icon-button", (n) => n.props.label === label);
const WHY = "Could not read the calendar: no backend";
const UNREADABLE = ".papote/calendar/events.json cannot be read, so the Calendar leaves it as it is: it is not valid JSON (line 1)";
const OTHER = "Could not read the calendar: the backend answered something else";
const NOT_LOADED = { title: "Events not loaded" };

describe("the tab when the events cannot be read", () => {
  it("tells it in a toast with Retry, and says Events not loaded in their place", async () => {
    await start("tab", (b) => void (b.failing.list = "no backend"));
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "calendar-tab-events", tone: "danger", text: WHY, action: { label: "Retry" } })]);
    expect(shell.one("ui-empty").props).toEqual(NOT_LOADED);
    expect(shell.all("ui-grid")).toEqual([]);
    expect(shell.all("ui-item-list")).toEqual([]);
    expect(shell.one("ui-page-header").props.meta).toBe("December 2026");
    expect(shell.text()).not.toContain("no backend");
    expect(shell.reds()).toEqual([]);
    // Read again by itself, failing the same: not told twice.
    await changed();
    expect(shell.toasts()).toHaveLength(1);
    // The person's Retry tells it again, in the place of its toast.
    await act(shell.byText("ui-button", "Retry"));
    expect(shell.toasts().map((t) => t.id)).toEqual(["calendar-tab-events", "calendar-tab-events"]);
    delete backend.failing.list;
    shell.pressToast("calendar-tab-events");
    await shell.settle();
    expect(shell.all("ui-empty")).toEqual([]);
    expect(rows()).toEqual(["Market", "Dentist"]);
    expect(shell.toasts()).toHaveLength(2);
    expect(shell.sent("notify")).toEqual([]);
  });

  it("keeps the events of these weeks when a later read fails, with no line about it, and tells a new failure only", async () => {
    await start("tab");
    // The backend answers, and says the file cannot be read.
    backend.problem = "it is not valid JSON (line 1)";
    await changed();
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "calendar-tab-events", tone: "danger", text: UNREADABLE, action: { label: "Retry" } })]);
    await changed();
    expect(shell.toasts()).toHaveLength(1);
    expect(rows()).toEqual(["Market", "Dentist"]);
    expect(shell.text()).not.toContain("cannot be read");
    expect(shell.text()).not.toContain("not loaded");
    expect(shell.reds()).toEqual([]);
    backend.problem = null;
    shell.handlers.list = () => ({ nothing: true });
    await changed();
    expect(shell.told("danger")).toEqual([UNREADABLE, OTHER]);
    expect(rows()).toEqual(["Market", "Dentist"]);
  });

  it("says Events not loaded for other weeks than those it read, and tells their failure as a new one", async () => {
    await start("tab");
    backend.failing.list = "no backend";
    await changed();
    expect(shell.told("danger")).toEqual([WHY]);
    expect(rows()).toEqual(["Market", "Dentist"]);
    // January was never read: December's events are not its own.
    await toolbar("next");
    expect(shell.one("ui-page-header").props.meta).toBe("January 2027");
    expect(shell.one("ui-empty").props).toEqual(NOT_LOADED);
    expect(rows()).toEqual([]);
    expect(shell.told("danger")).toEqual([WHY, WHY]);
    // Back in December, its events are gone too: read again once the backend answers.
    await toolbar("previous");
    expect(shell.one("ui-empty").props).toEqual(NOT_LOADED);
    expect(shell.toasts().map((t) => t.id)).toEqual(["calendar-tab-events", "calendar-tab-events", "calendar-tab-events"]);
    delete backend.failing.list;
    await act(shell.byText("ui-button", "Retry"));
    expect(shell.all("ui-empty")).toEqual([]);
    expect(rows()).toEqual(["Market", "Dentist"]);
    expect(shell.toasts()).toHaveLength(3);
    expect(shell.reds()).toEqual([]);
  });
});

describe("a change that runs on", () => {
  it("says it started only once it has run for a while, then how it ended, in the same toast", async () => {
    let answer: () => void = () => {};
    let failing = false;
    await start("tab", (_b, handlers) => {
      for (const name of ["add", "remove"]) {
        const real = handlers[name];
        if (!real) throw new Error(`no ${name}`);
        handlers[name] = (a) =>
          new Promise((resolve, reject) => {
            answer = () => (failing ? reject(new Error("denied")) : resolve(real(a)));
          });
      }
    });
    // The timers are the test's from here: the change is held, and time moves when the test says.
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"], now: Date.now() });
    // `ms` pass, then enough 1 ms turns for an answer and the reads that follow it to come and go
    // (a timer set while the clock ticks is due 1 ms later).
    const turn = async (ms = 0): Promise<void> => {
      await vi.advanceTimersByTimeAsync(ms);
      for (let i = 0; i < 12; i += 1) await vi.advanceTimersByTimeAsync(1);
    };
    const send = async (node: Node, name: string, payload: unknown = null): Promise<void> => {
      shell.event(node, name, payload);
      await turn();
    };
    const told = () => shell.toasts().map((t) => [t.id, t.tone, t.text]);
    const add = async (title: string): Promise<void> => {
      await send(shell.one("ui-page-toolbar"), "press", { key: "add" });
      await send(shell.one("ui-text-field", { label: "Title" }), "input", { value: title });
      await send(shell.one("ui-form-dialog"), "submit");
      expect(shell.calls.at(-1)?.handler).toBe("add");
    };
    const remove = async (title: string): Promise<void> => {
      await send(iconButton(`Delete ${title}`), "press");
      await send(shell.one("ui-confirm"), "confirm");
      expect(shell.calls.at(-1)?.handler).toBe("remove");
    };

    await add("Call Ana");
    await turn(SLOW_MS / 2);
    expect(told()).toEqual([]);
    await turn(SLOW_MS / 2);
    expect(told()).toEqual([["calendar-save", "neutral", "Saving Call Ana…"]]);
    expect(shell.one("ui-form-dialog").props.busy).toBe(true);
    answer();
    await turn();
    expect(told().at(-1)).toEqual(["calendar-save", undefined, "Call Ana was saved."]);
    expect(told()).toHaveLength(2);
    expect(shell.all("ui-form-dialog")).toEqual([]);

    // A save that ends sooner says nothing in a toast.
    await add("Lunch");
    answer();
    await turn();
    await turn(SLOW_MS);
    expect(told()).toHaveLength(2);
    expect(rows()).toEqual(["Market", "Call Ana", "Lunch", "Dentist"]);

    // A delete that fails after its start was told takes the start's place.
    failing = true;
    await remove("Call Ana");
    await turn(SLOW_MS);
    expect(told().at(-1)).toEqual(["calendar-delete", "neutral", "Deleting Call Ana…"]);
    answer();
    await turn();
    expect(told().at(-1)).toEqual(["calendar-delete", "danger", "Could not delete Call Ana: denied"]);
    expect(told()).toHaveLength(4);
    expect(shell.all("ui-confirm")).toEqual([]);

    // One that works after its start was told says so there; one that ends sooner says nothing.
    failing = false;
    await remove("Call Ana");
    await turn(SLOW_MS);
    answer();
    await turn();
    expect(told().slice(4)).toEqual([["calendar-delete", "neutral", "Deleting Call Ana…"], ["calendar-delete", undefined, "Call Ana was deleted."]]);
    await remove("Lunch");
    answer();
    await turn();
    await turn(SLOW_MS);
    expect(told()).toHaveLength(6);
    expect(rows()).toEqual(["Market", "Dentist"]);
    expect(shell.reds()).toEqual([]);
    expect(shell.refused).toEqual([]);
  });
});

describe("the Upcoming events panel when the events cannot be read", () => {
  it("tells it in a toast with Retry, once for the same failure, and says Events not loaded in their place", async () => {
    await start("panel", (b) => void (b.failing.list = "no backend"));
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "calendar-panel-events", tone: "danger", text: WHY, action: { label: "Retry" } })]);
    expect(shell.text()).toBe("Events not loaded Retry Open the calendar");
    expect(shell.one("ui-text").props).toMatchObject({ emphasis: "low" });
    expect(shell.all("ui-item-list")).toEqual([]);
    expect(shell.one("ui-link").props.href).toBe("papote:calendar");
    expect(shell.reds()).toEqual([]);
    // Shown again or told of a change, it reads again by itself: the same failure is not told twice.
    shell.visibility(false);
    shell.visibility(true);
    await shell.settle();
    await changed();
    expect(lists()).toBe(3);
    expect(shell.toasts()).toHaveLength(1);
    // The person's Retry tells it again, in the place of its toast.
    await act(shell.byText("ui-button", "Retry"));
    expect(shell.toasts().map((t) => t.id)).toEqual(["calendar-panel-events", "calendar-panel-events"]);
    delete backend.failing.list;
    await act(shell.byText("ui-button", "Retry"));
    expect(rows()).toEqual(["Market", "Dentist"]);
    expect(shell.text()).not.toContain("not loaded");
    expect(shell.toasts()).toHaveLength(2);
  });

  it("keeps the events it read when a later read fails, and reads again from the toast", async () => {
    await start("panel");
    const real = shell.handlers.list as Handler;
    backend.problem = "it is not valid JSON (line 1)";
    await changed();
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "calendar-panel-events", tone: "danger", text: UNREADABLE, action: { label: "Retry" } })]);
    expect(rows()).toEqual(["Market", "Dentist"]);
    expect(shell.text()).not.toContain("cannot be read");
    expect(shell.text()).not.toContain("not loaded");
    expect(shell.reds()).toEqual([]);
    backend.problem = null;
    shell.handlers.list = () => 42;
    await changed();
    expect(shell.told("danger")).toEqual([UNREADABLE, OTHER]);
    expect(rows()).toEqual(["Market", "Dentist"]);
    shell.handlers.list = real;
    backend.events.push({ id: "n", title: "New", date: "2026-12-21" });
    shell.pressToast("calendar-panel-events");
    await shell.settle();
    expect(rows()).toEqual(["Market", "Dentist", "New"]);
    expect(shell.toasts()).toHaveLength(2);
    // The panel reads at a change and when shown, never on a timer: no bell entry for a failure that would keep coming.
    expect(shell.sent("notify")).toEqual([]);
  });
});

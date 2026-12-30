// Repeating events in the Calendar tab (views/repeatForm.ts, eventForm.ts, month.ts) against a
// stand-in shell and backend: adding a repeating event, changing one day of it or all its
// repeats, deleting one day or all, and how its days are listed. The stand-in backend lists the
// days of a repeating event as the real one does: one event per day, the same id, `first` and
// `repeat` on each. Today is Saturday 19 December 2026.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CalendarEvent } from "../views/model.ts";
import { FakeBackend } from "./backend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadTab.ts";

const standup = (date: string): CalendarEvent => ({
  id: "w", title: "Standup", date, first: "2026-12-05", start: "09:00", repeat: { every: "weekly" },
});
const EVENTS: CalendarEvent[] = [standup("2026-12-05"), standup("2026-12-12"), standup("2026-12-19"), standup("2026-12-26")];

let shell: FakeShell;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 11, 19, 10, 0));
});
afterEach(() => vi.useRealTimers());

async function start(events = EVENTS): Promise<void> {
  const backend = new FakeBackend(events.map((e) => ({ ...e })));
  shell = new FakeShell(backend.handlers());
  backend.shell = shell;
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init("shell.tab", { tab: "calendar", path: [], query: {} });
  await shell.settle();
}

async function act(node: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(node, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const labelled = (tag: string, label: string) => shell.find(tag, (n) => n.props.label === label);
const pick = (tag: string, label: string, value: unknown) => act(labelled(tag, label), "change", { value });
const dialog = () => shell.one("ui-form-dialog");
const lastCall = (handler: string) => shell.calls.filter((c) => c.handler === handler).at(-1)?.args;

describe("adding a repeating event", () => {
  it("offers every how many and when it stops once it repeats", async () => {
    await start();
    await act(shell.one("ui-page-toolbar"), "press", { key: "add" });
    await act(shell.find("ui-text-field", (n) => n.props.label === "Title"), "input", { value: "Review" });
    expect(labelled("ui-select", "Repeats").props.options).toEqual([
      { value: "", label: "Does not repeat" },
      { value: "daily", label: "Every day" },
      { value: "weekly", label: "Every week" },
      { value: "monthly", label: "Every month" },
      { value: "yearly", label: "Every year" },
    ]);
    await pick("ui-select", "Repeats", "weekly");
    expect(labelled("ui-number-field", "Every").props).toMatchObject({ value: 1, unit: "week", min: 1, max: 99 });
    await pick("ui-number-field", "Every", 2);
    expect(labelled("ui-number-field", "Every").props.unit).toBe("weeks");
    expect(labelled("ui-select", "Stops").props.value).toBe("never");

    await pick("ui-select", "Stops", "until");
    expect(labelled("ui-date-field", "Last day").props.min).toBe("2026-12-19");
    await pick("ui-number-field", "Every", 0);
    await act(dialog(), "submit");
    expect(shell.fieldErrors()).toEqual({ Every: "Enter a number from 1 to 99.", "Last day": "Pick the last day it repeats on." });
    expect(shell.toasts()).toEqual([]);
    // Built again with another rule, a field keeps its error; no longer shown, it loses it.
    await pick("ui-select", "Repeats", "daily");
    expect(shell.fieldErrors()).toEqual({ Every: "Enter a number from 1 to 99.", "Last day": "Pick the last day it repeats on." });
    await pick("ui-select", "Stops", "never");
    await pick("ui-select", "Stops", "until");
    expect(shell.fieldErrors()).toEqual({ Every: "Enter a number from 1 to 99." });
    await pick("ui-select", "Repeats", "weekly");
    await pick("ui-number-field", "Every", 2);
    expect(shell.fieldErrors()).toEqual({});
    await pick("ui-date-field", "Last day", "2027-01-31");
    await pick("ui-select", "Stops", "count");
    expect(shell.all("ui-date-field").map((n) => n.props.label)).toEqual(["Day"]);
    await pick("ui-number-field", "Times", 4);
    // An unknown choice changes nothing.
    await pick("ui-select", "Stops", "sometime");
    await pick("ui-select", "Repeats", "hourly");
    expect(shell.all("ui-number-field").map((n) => n.props.label)).toEqual(["Every", "Times"]);

    await act(dialog(), "submit");
    expect(lastCall("add")).toEqual({ title: "Review", date: "2026-12-19", repeat: { every: "weekly", interval: 2, count: 4 } });
  });

  it("keeps the last day's field from going before the first day, as that day changes", async () => {
    await start();
    await act(shell.one("ui-page-toolbar"), "press", { key: "add" });
    await pick("ui-select", "Repeats", "daily");
    await pick("ui-select", "Stops", "until");
    const min = () => labelled("ui-date-field", "Last day").props.min;
    expect(min()).toBe("2026-12-19");
    await pick("ui-date-field", "Day", "2026-12-25");
    expect(min()).toBe("2026-12-25");
    // No first day: no bound, until one is picked again.
    await pick("ui-date-field", "Day", "");
    expect(min()).toBeNull();
    // While the field is not shown, a change of day touches nothing; shown again, it has the day's bound.
    await pick("ui-select", "Stops", "never");
    await pick("ui-date-field", "Day", "2026-12-29");
    await pick("ui-select", "Stops", "until");
    expect(min()).toBe("2026-12-29");
    await pick("ui-select", "Repeats", "");
    await pick("ui-date-field", "Day", "2026-12-30");
    await pick("ui-select", "Repeats", "weekly");
    expect(min()).toBe("2026-12-30");
  });

  it("says that a monthly repeat skips short months, and drops the rule when it no longer repeats", async () => {
    await start();
    await act(shell.one("ui-page-toolbar"), "press", { key: "add" });
    await pick("ui-select", "Repeats", "monthly");
    expect(shell.text(dialog())).toContain("Months without this day are skipped.");
    await pick("ui-select", "Repeats", "");
    expect(shell.all("ui-number-field")).toEqual([]);
    await act(shell.find("ui-text-field", (n) => n.props.label === "Title"), "input", { value: "Once" });
    await act(dialog(), "submit");
    expect(lastCall("add")).toEqual({ title: "Once", date: "2026-12-19" });
  });
});

describe("one day of a repeating event, or all of it", () => {
  it("lists each day with how it repeats", async () => {
    await start();
    expect(shell.one("ui-table-row").props.key).toBe('["w","2026-12-19"]');
    expect(shell.rowText("Standup")).toBe("9:00 AM Standup Every week");
    await act(shell.one("ui-segmented"), "change", { value: "agenda" });
    expect(shell.all("ui-table-row").map((n) => n.props.key)).toEqual(["05", "12", "19", "26"].map((d) => `["w","2026-12-${d}"]`));
  });

  it("tells a day of a repeating event from an event whose id looks like it", async () => {
    // An id may hold anything: this one is what a day of the Standup was once keyed by.
    await start([...EVENTS, { id: "w@2026-12-19", title: "Lookalike", date: "2026-12-26" }]);
    await act(shell.one("ui-segmented"), "change", { value: "agenda" });
    const keys = shell.all("ui-table-row").map((n) => String(n.props.key));
    expect(new Set(keys).size).toBe(5);
    const pickRow = (key: string) => act(shell.one("ui-table"), "rowclick", { key, via: "mouse" });
    await pickRow('["w","2026-12-12"]');
    expect(shell.navigations.at(-1)).toBe(JSON.stringify({ day: "2026-12-12", view: "agenda" }));
    await pickRow('["w@2026-12-19",null]');
    expect(shell.navigations.at(-1)).toBe(JSON.stringify({ day: "2026-12-26", view: "agenda" }));
    await pickRow('["w","2026-12-19"]');
    expect(shell.navigations.at(-1)).toBe(JSON.stringify({ day: "2026-12-19", view: "agenda" }));
  });

  it("changes only the day picked by default, without its rule", async () => {
    await start();
    await act(labelled("ui-icon-button", "Edit Standup"), "press");
    expect(labelled("ui-segmented", "Change").props).toMatchObject({ value: "one" });
    expect(labelled("ui-date-field", "Day").props.value).toBe("2026-12-19");
    expect(shell.all("ui-select")).toEqual([]);
    await pick("ui-time-field", "Starts", "10:00");
    await act(dialog(), "submit");
    expect(lastCall("update")).toEqual({ id: "w", occurrence: "2026-12-19", title: "Standup", date: "2026-12-19", start: "10:00" });
  });

  it("changes all the repeats from the first day, the rule with it", async () => {
    await start();
    await act(labelled("ui-icon-button", "Edit Standup"), "press");
    await pick("ui-date-field", "Day", "2026-12-20");
    await pick("ui-segmented", "Change", "all");
    expect(labelled("ui-date-field", "First day").props.value).toBe("2026-12-05");
    expect(labelled("ui-select", "Repeats").props.value).toBe("weekly");
    // Back and forth: each scope keeps its own day.
    await pick("ui-segmented", "Change", "one");
    expect(labelled("ui-date-field", "Day").props.value).toBe("2026-12-20");
    await pick("ui-segmented", "Change", "nonsense");
    await pick("ui-segmented", "Change", "all");
    await pick("ui-select", "Repeats", "daily");
    await act(dialog(), "submit");
    expect(lastCall("update")).toEqual({ id: "w", title: "Standup", date: "2026-12-05", start: "09:00", repeat: { every: "daily" } });
  });

  it("deletes only the day picked, or all the repeats", async () => {
    await start();
    await act(labelled("ui-icon-button", "Delete Standup"), "press");
    const choice = labelled("ui-radio-group", "Delete");
    expect(choice.props).toMatchObject({ value: "one" });
    expect((choice.props.options as { label: string }[]).map((o) => o.label)).toEqual(["Only this day", "This event and all its repeats"]);
    expect(shell.one("ui-confirm").props.text).toBe(
      "Standup is removed from the calendar, on Saturday, December 19, 2026 only or on all its days as chosen below. This cannot be undone.",
    );
    await act(shell.one("ui-confirm"), "confirm");
    expect(lastCall("remove")).toEqual({ id: "w", occurrence: "2026-12-19" });

    await act(shell.one("ui-segmented"), "change", { value: "agenda" });
    await act(shell.find("ui-icon-button", (n) => n.props.label === "Delete Standup"), "press");
    await pick("ui-radio-group", "Delete", "all");
    await act(shell.one("ui-confirm"), "confirm");
    expect(lastCall("remove")).toEqual({ id: "w" });
  });
});

// Repeating events in the Calendar tab (views/repeatForm.ts, eventForm.ts, month.ts) against a
// stand-in shell and backend: adding a repeating event, changing one day of it or all its
// repeats, deleting one day or all, and how its days are listed. The stand-in backend lists the
// days of a repeating event as the real one does: one event per day, the same id, `first` and
// `repeat` on each. Today is Saturday 19 December 2026.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CalendarEvent } from "../views/model.ts";
import { FakeBackend } from "./backend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";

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

async function start(): Promise<void> {
  const backend = new FakeBackend(EVENTS.map((e) => ({ ...e })));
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
    await act(dialog(), "submit");
    expect(dialog().props.error).toBe("Pick the last day it repeats on.");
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
    expect(shell.find("ui-list-item", (n) => n.props.label === "Standup").props).toMatchObject({ key: "w@2026-12-19", detail: "9:00 AM · Every week" });
    await act(shell.one("ui-segmented"), "change", { value: "agenda" });
    expect(shell.all("ui-list-item").map((n) => n.props.key)).toEqual(["w@2026-12-05", "w@2026-12-12", "w@2026-12-19", "w@2026-12-26"]);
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
    await act(shell.one("ui-confirm"), "confirm");
    expect(lastCall("remove")).toEqual({ id: "w", occurrence: "2026-12-19" });

    await act(shell.one("ui-segmented"), "change", { value: "agenda" });
    await act(shell.find("ui-icon-button", (n) => n.props.label === "Delete Standup"), "press");
    await pick("ui-radio-group", "Delete", "all");
    await act(shell.one("ui-confirm"), "confirm");
    expect(lastCall("remove")).toEqual({ id: "w" });
  });
});

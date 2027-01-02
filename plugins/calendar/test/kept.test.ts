// What the Calendar tab keeps (views/kept.ts) across a stop of its view, as the shell stops it when
// its tab is left: the event form left open comes back with what was typed in it, for the day of the
// event it edits; saved, closed, or for an event gone, it does not. Each test leaves the tab (the
// view is disposed, which writes what waits) and starts a new one on what was kept.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { readFormDraft } from "../views/kept.ts";
import type { CalendarEvent } from "../views/model.ts";
import { FakeBackend } from "./backend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadTab.ts";

const KEY = "event.draft";
const standup = (date: string): CalendarEvent => ({
  id: "w", title: "Standup", date, first: "2026-12-05", start: "09:00", repeat: { every: "weekly" },
});
const EVENTS: CalendarEvent[] = [{ id: "b", title: "Dentist", date: "2026-12-19" }, standup("2026-12-12"), standup("2026-12-19")];

let shell: FakeShell;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 11, 19, 10, 0));
});
afterEach(() => vi.useRealTimers());

/** Starts the tab on `kept` (the values a former view left), with the backend's `events`. */
async function start(kept: Map<string, unknown> = new Map(), events = EVENTS): Promise<void> {
  const backend = new FakeBackend(events.map((e) => ({ ...e })));
  shell = new FakeShell(backend.handlers());
  backend.shell = shell;
  for (const [k, v] of kept) shell.kept.set(k, v);
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init("shell.tab", { tab: "calendar", path: [], query: {} });
  await shell.settle();
}

/** The person leaves the tab: the view is stopped; what it kept is answered. */
async function leave(): Promise<Map<string, unknown>> {
  shell.post({ t: "dispose" });
  await shell.settle();
  return new Map(shell.kept);
}

async function act(node: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(node, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const labelled = (tag: string, label: string) => shell.find(tag, (n) => n.props.label === label);
const pick = (tag: string, label: string, value: unknown) => act(labelled(tag, label), "change", { value });
const dialogs = () => shell.all("ui-form-dialog");
const lastCall = (handler: string) => shell.calls.filter((c) => c.handler === handler).at(-1)?.args;
const keptDraft = () => shell.kept.get(KEY) ?? null;

describe("the event form left open", () => {
  it("comes back with every field as it was typed, and is gone once closed", async () => {
    await start();
    await act(shell.one("ui-page-toolbar"), "press", { key: "add" });
    await act(labelled("ui-text-field", "Title"), "input", { value: "Review" });
    await act(shell.one("ui-checkbox"), "change", { checked: false });
    await pick("ui-time-field", "Starts", "14:00");
    await pick("ui-select", "Repeats", "weekly");
    await pick("ui-number-field", "Every", 2);
    await pick("ui-select", "Stops", "until");
    await pick("ui-date-field", "Last day", "2027-02-01");
    await pick("ui-select", "Stops", "count");
    await pick("ui-number-field", "Times", 4);
    await act(labelled("ui-text-area", "Note"), "input", { value: "Slides first" });
    const kept = await leave();

    await start(kept);
    expect(dialogs()).toHaveLength(1);
    expect(dialogs()[0]?.props.title).toBe("Add an event");
    expect(labelled("ui-text-field", "Title").props.value).toBe("Review");
    expect(shell.one("ui-checkbox").props.checked).toBe(false);
    expect(labelled("ui-time-field", "Starts").props.value).toBe("14:00");
    expect(labelled("ui-select", "Repeats").props.value).toBe("weekly");
    expect(labelled("ui-number-field", "Every").props.value).toBe(2);
    expect(labelled("ui-number-field", "Times").props.value).toBe(4);
    const note = labelled("ui-text-area", "Note");
    expect(note.props).toMatchObject({ value: "Slides first", keep: "event.note" });

    await act(dialogs()[0] as Node, "close");
    expect(dialogs()).toEqual([]);
    await start(await leave());
    expect(dialogs()).toEqual([]);
    expect(keptDraft()).toBeNull();
  });

  it("edits the same day of a repeating event, in the scope picked, and is gone once saved", async () => {
    await start();
    await act(labelled("ui-icon-button", "Edit Standup"), "press");
    await pick("ui-segmented", "Change", "all");
    await pick("ui-date-field", "First day", "2026-12-06");
    await start(await leave());
    expect(dialogs()[0]?.props.title).toBe("Edit the event");
    expect(labelled("ui-segmented", "Change").props.value).toBe("all");
    expect(labelled("ui-date-field", "First day").props.value).toBe("2026-12-06");
    // Each scope keeps its own day.
    await pick("ui-segmented", "Change", "one");
    expect(labelled("ui-date-field", "Day").props.value).toBe("2026-12-19");
    await pick("ui-segmented", "Change", "all");
    await act(dialogs()[0] as Node, "submit");
    expect(lastCall("update")).toEqual({ id: "w", title: "Standup", date: "2026-12-06", start: "09:00", repeat: { every: "weekly" } });
    expect(dialogs()).toEqual([]);
    await start(await leave());
    expect(dialogs()).toEqual([]);
    expect(keptDraft()).toBeNull();
  });

  it("is dropped when the event it edits is gone", async () => {
    await start();
    await act(labelled("ui-icon-button", "Edit Dentist"), "press");
    await act(labelled("ui-text-field", "Title"), "input", { value: "Dentist, moved" });
    const kept = await leave();
    await start(kept, EVENTS.filter((e) => e.id !== "b"));
    expect(dialogs()).toEqual([]);
    await leave();
    expect(keptDraft()).toBeNull();
  });

  it("keeps nothing for a form opened and left as it was, and opens none from a value of another shape", async () => {
    await start(new Map([[KEY, { scope: "all", day: "2026-12-19" }]]));
    expect(dialogs()).toEqual([]);
    await act(shell.one("ui-page-toolbar"), "press", { key: "add" });
    await start(await leave());
    expect(dialogs()).toEqual([]);
  });

  it("comes back when the words change under it", async () => {
    await start();
    await act(shell.one("ui-page-toolbar"), "press", { key: "add" });
    await act(labelled("ui-text-field", "Title"), "input", { value: "Review" });
    shell.environment("shell.tab", { tab: "calendar", path: [], query: {} }, "regular", "fr");
    await shell.settle();
    expect(dialogs()).toHaveLength(1);
    expect(shell.one("ui-text-field").props.value).toBe("Review");
  });
});

describe("a kept form read back", () => {
  const draft = { title: "T", date: "2026-12-19", allDay: true, start: "", end: "", note: "", every: "", interval: 1, ends: "never", until: "", count: null };
  const form = { event: null, day: "2026-12-19", scope: "all", dates: { one: "2026-12-19", all: "2026-12-19" }, draft };

  it("takes a whole one and refuses any field of another kind", () => {
    expect(readFormDraft(form)).toEqual(form);
    expect(readFormDraft({ ...form, event: { id: "w", date: "2026-12-19" } })?.event).toEqual({ id: "w", date: "2026-12-19" });
    for (const bad of [
      null, [], { ...form, scope: "some" }, { ...form, day: "19/12" }, { ...form, dates: null }, { ...form, dates: { one: 1, all: "" } },
      { ...form, event: { id: "w" } }, { ...form, event: "w" }, { ...form, draft: null }, { ...form, draft: { ...draft, title: 3 } },
      { ...form, draft: { ...draft, allDay: "yes" } }, { ...form, draft: { ...draft, every: "hourly" } },
      { ...form, draft: { ...draft, interval: "2" } }, { ...form, draft: { ...draft, count: Number.NaN } }, { ...form, draft: { ...draft, ends: "later" } },
    ]) expect(readFormDraft(bad)).toBeUndefined();
  });
});

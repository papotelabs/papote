// The Calendar tab's dialogs (views/eventForm.ts) against a stand-in shell and backend: adding an
// event (and what the form refuses, under its fields), editing one, deleting one, and failures
// from the backend: a save's in the dialog, a delete's in a toast (a change that runs on:
// test/failures.test.ts).

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CalendarEvent } from "../views/model.ts";
import { FakeBackend } from "./backend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadTab.ts";

const EVENTS: CalendarEvent[] = [{ id: "b", title: "Dentist", date: "2026-12-19", start: "09:00", end: "09:30", note: "Bring the card" }];

let shell: FakeShell;
let backend: FakeBackend;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 11, 19, 10, 0));
});
afterEach(() => vi.useRealTimers());

async function start(events = EVENTS): Promise<void> {
  backend = new FakeBackend(events.map((e) => ({ ...e })));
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

const field = (label: string) => shell.find("ui-text-field", (n) => n.props.label === label);
const type = (label: string, value: string) => act(field(label), "input", { value });
const labelled = (tag: string, label: string) => shell.find(tag, (n) => n.props.label === label);
/** Picks `value` in the date, time, number or select field labelled `label`. */
const pick = (tag: string, label: string, value: unknown) => act(labelled(tag, label), "change", { value });
const dialog = () => shell.one("ui-form-dialog");
const timeFields = () => shell.all("ui-time-field");
const rows = () => shell.titles();
const iconButton = (label: string) => shell.find("ui-icon-button", (n) => n.props.label === label);

describe("adding an event", () => {
  it("opens on the picked day, tells every wrong field under it, clears an error once edited, then adds and closes", async () => {
    await start();
    await act(shell.one("ui-page-toolbar"), "press", { key: "add" });
    expect(dialog().props).toMatchObject({ open: true, title: "Add an event", submitLabel: "Add event" });
    // The day is a date field (its picker, the locale's format); no text field for it.
    expect(labelled("ui-date-field", "Day").props.value).toBe("2026-12-19");
    expect(shell.all("ui-text-field").map((n) => n.props.label)).toEqual(["Title"]);
    // All day: no time fields at all; it does not repeat.
    expect(timeFields()).toEqual([]);
    expect(labelled("ui-select", "Repeats").props.value).toBe("");
    expect(shell.all("ui-number-field")).toEqual([]);

    // What the form refuses is told under each wrong field at once, never in a toast; editing a field clears its error.
    await pick("ui-date-field", "Day", "");
    await act(dialog(), "submit");
    expect(shell.fieldErrors()).toEqual({ Title: "Enter a title.", Day: "Pick the event's day." });
    await type("Title", "Call Ana");
    expect(shell.fieldErrors()).toEqual({ Day: "Pick the event's day." });
    await pick("ui-date-field", "Day", "2026-12-19");
    expect(shell.fieldErrors()).toEqual({});
    // Too long says so as it is typed, rather than cutting the text.
    expect(field("Title").props.maxLength).toBeUndefined();
    await type("Title", "x".repeat(201));
    expect(shell.fieldErrors()).toEqual({ Title: "Shorten the title to 200 characters or fewer." });
    await type("Title", "Call Ana");
    await act(shell.one("ui-text-area"), "input", { value: "n".repeat(2001) });
    expect(shell.fieldErrors()).toEqual({ Note: "Shorten the note to 2,000 characters or fewer." });
    await act(shell.one("ui-checkbox"), "change", { checked: false });
    // The two times side by side, alike: neither carries a hint that would push it out of line.
    const [starts, ends] = timeFields();
    expect([starts?.props.label, ends?.props.label]).toEqual(["Starts", "Ends"]);
    expect([starts?.props.hint, ends?.props.hint]).toEqual([undefined, undefined]);
    expect(shell.text(dialog())).toContain("The end may be left empty.");
    await pick("ui-time-field", "Starts", "07:00");
    await act(shell.one("ui-checkbox"), "change", { checked: true });
    expect(timeFields()).toEqual([]);
    await act(shell.one("ui-checkbox"), "change", { checked: false });
    expect(labelled("ui-time-field", "Starts").props.value).toBe("07:00");
    await pick("ui-time-field", "Starts", "");
    await act(dialog(), "submit");
    expect(shell.fieldErrors()).toEqual({ Starts: "Enter a start time, or tick All day.", Note: "Shorten the note to 2,000 characters or fewer." });
    // Hidden, the times lose their error; shown again, they have none.
    await act(shell.one("ui-checkbox"), "change", { checked: true });
    await act(shell.one("ui-checkbox"), "change", { checked: false });
    expect(shell.fieldErrors()).toEqual({ Note: "Shorten the note to 2,000 characters or fewer." });
    await pick("ui-time-field", "Starts", "18:00");
    await pick("ui-time-field", "Ends", "17:00");
    await act(shell.one("ui-text-area"), "input", { value: "About the trip" });
    await act(dialog(), "submit");
    expect(shell.fieldErrors()).toEqual({ Ends: "Pick an end time after the start." });
    expect(shell.calls.some((c) => c.handler === "add")).toBe(false);
    expect(dialog().props.open).toBe(true);
    await pick("ui-time-field", "Ends", "18:30");
    await act(dialog(), "submit");
    // Saved at once: no toast says so.
    expect(shell.toasts()).toEqual([]);
    expect(shell.reds()).toEqual([]);

    expect(shell.calls.find((c) => c.handler === "add")?.args).toEqual({
      title: "Call Ana", date: "2026-12-19", start: "18:00", end: "18:30", note: "About the trip",
    });
    expect(shell.all("ui-form-dialog")).toEqual([]);
    expect(rows()).toEqual(["Dentist", "Call Ana"]);
  });

  it("tells a save the backend refuses in the dialog, with its cause, and keeps the dialog open with what was typed", async () => {
    await start();
    const why = "the calendar already holds 5000 events";
    backend.failing.add = why;
    await act(shell.one("ui-page-toolbar"), "press", { key: "add" });
    await type("Title", " One more ");
    await act(dialog(), "submit");
    expect(shell.toasts()).toEqual([]);
    expect(dialog().props).toMatchObject({ open: true, busy: null, error: `The event was not saved: ${why}`, cause: why });
    expect(shell.reds()).toEqual([]);
    // Done again, it is saved, and no toast says so.
    delete backend.failing.add;
    await act(dialog(), "submit");
    expect(shell.all("ui-form-dialog")).toEqual([]);
    expect(rows()).toEqual(["One more", "Dentist"]);
    expect(shell.toasts()).toEqual([]);
  });

  it("closes on cancel, and a second dialog replaces the first", async () => {
    await start();
    await act(shell.one("ui-page-toolbar"), "press", { key: "add" });
    await act(shell.one("ui-page-toolbar"), "press", { key: "add" });
    expect(shell.all("ui-form-dialog")).toHaveLength(1);
    await act(dialog(), "close", { reason: "escape" });
    expect(shell.all("ui-form-dialog")).toEqual([]);
    expect(shell.calls.some((c) => c.handler === "add")).toBe(false);
  });
});

describe("editing and deleting", () => {
  it("edits an event from its row", async () => {
    await start();
    await act(iconButton("Edit Dentist"), "press");
    expect(dialog().props.title).toBe("Edit the event");
    expect(field("Title").props.value).toBe("Dentist");
    expect(labelled("ui-time-field", "Starts").props.value).toBe("09:00");
    // Not repeating: no choice between one day and all.
    expect(shell.all("ui-segmented").map((n) => n.props.label)).toEqual(["View"]);
    await act(shell.one("ui-checkbox"), "change", { checked: true });
    await pick("ui-date-field", "Day", "2026-12-21");
    await act(dialog(), "submit");
    expect(shell.calls.find((c) => c.handler === "update")?.args).toEqual({ id: "b", title: "Dentist", date: "2026-12-21", note: "Bring the card" });
    expect(rows()).toEqual([]);
  });

  it("deletes an event once confirmed", async () => {
    await start();
    await act(iconButton("Delete Dentist"), "press");
    const confirm = shell.one("ui-confirm");
    expect(confirm.props).toMatchObject({
      title: "Delete Dentist?",
      text: "Dentist on Saturday, December 19, 2026 is removed from the calendar. This cannot be undone.",
      confirmLabel: "Delete event",
      tone: "danger",
    });
    await act(confirm, "confirm");
    expect(shell.calls.find((c) => c.handler === "remove")?.args).toEqual({ id: "b" });
    expect(shell.all("ui-confirm")).toEqual([]);
    expect(rows()).toEqual([]);
    // No event left on the day: an empty state, not an empty table.
    expect(shell.all("ui-table")).toEqual([]);
    expect(shell.one("ui-empty").props).toMatchObject({ icon: "calendar", title: "No event on this day" });
  });

  it("keeps a very long title out of the delete dialog's head, whole in its text", async () => {
    const title = "Long ".repeat(40).trim();
    await start([{ id: "l", title, date: "2026-12-19" }]);
    await act(iconButton(`Delete ${title}`), "press");
    const props = shell.one("ui-confirm").props;
    expect(props.title).toBe(`Delete ${title.slice(0, 59)}…?`);
    expect(String(props.text)).toContain(title);
  });

  it("builds no node the dialogs of an event without repeats do not show", async () => {
    // A node built and never inserted keeps its handler for good: only what a removed dialog held
    // is forgotten. The view numbers each node it builds, so the numbers tell.
    const built = (node: Node) => [...shell.walk(node.id)].map((n) => Number(n.id.slice(1))).sort((a, b) => a - b);
    await start();
    await act(iconButton("Edit Dentist"), "press");
    // Every number from the form's first node to its last is a node of the form: no choice of scope built aside.
    const form = built(dialog());
    expect(form).toHaveLength((form.at(-1) as number) - (form[0] as number) + 1);
    await act(dialog(), "close", { reason: "escape" });
    await act(iconButton("Delete Dentist"), "press");
    const first = built(shell.one("ui-confirm"));
    await act(shell.one("ui-confirm"), "close", { reason: "button" });
    await act(iconButton("Delete Dentist"), "press");
    // The confirmation is one node, and the next node built is the next confirmation.
    expect(first).toHaveLength(1);
    expect(built(shell.one("ui-confirm"))).toEqual([(first[0] as number) + 1]);
  });

  it("tells a delete that failed in a toast, and cancelling deletes nothing", async () => {
    await start();
    backend.failing.remove = "there is no event b";
    await act(iconButton("Delete Dentist"), "press");
    await act(shell.one("ui-confirm"), "confirm");
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "calendar-delete", tone: "danger", text: "Could not delete Dentist: there is no event b" })]);
    expect(shell.toasts()[0]?.action).toBeUndefined();
    expect(shell.all("ui-confirm")).toEqual([]);
    expect(shell.text()).not.toContain("there is no event");
    expect(shell.reds()).toEqual([]);
    await act(iconButton("Delete Dentist"), "press");
    await act(shell.one("ui-confirm"), "close", { reason: "button" });
    expect(shell.all("ui-confirm")).toEqual([]);
    expect(rows()).toEqual(["Dentist"]);
  });
});

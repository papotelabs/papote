// The checks on what the backend answers and on the event form (views/model.ts), and the words
// and date formats (views/strings.ts).

import { describe, expect, it } from "vitest";
import { byDay, checkDraft, draftOf, emptyDraft, isEvent, readListed, type Draft } from "../views/model.ts";
import { strings } from "../views/strings.ts";

const draft = (over: Partial<Draft> = {}): Draft => ({ ...emptyDraft("2026-12-19"), title: "Dentist", ...over });

describe("answers from the backend", () => {
  it("keeps the events of the right shape", () => {
    expect(isEvent({ id: "a", title: "A", date: "2026-12-19", start: "09:00" })).toBe(true);
    expect(isEvent({ id: "a", title: "A", date: "2026-12-32" })).toBe(false);
    expect(isEvent({ id: "a", title: "A", date: "2026-12-19", note: 3 })).toBe(false);
    expect(isEvent(null)).toBe(false);
    const listed = readListed({ events: [{ id: "a", title: "A", date: "2026-12-19" }, { junk: true }], problem: null });
    expect(listed).toEqual({ events: [{ id: "a", title: "A", date: "2026-12-19" }], problem: null });
    expect(readListed({ events: [], problem: "bad" })?.problem).toBe("bad");
    expect(readListed({ events: {} })).toBeNull();
    expect(readListed("x")).toBeNull();
  });

  it("groups events by day", () => {
    const a = { id: "a", title: "A", date: "2026-12-19" };
    const b = { id: "b", title: "B", date: "2026-12-19" };
    const c = { id: "c", title: "C", date: "2026-12-20" };
    expect([...byDay([a, b, c])]).toEqual([["2026-12-19", [a, b]], ["2026-12-20", [c]]]);
  });
});

describe("the event form", () => {
  it("sends trimmed fields, and no times for an all-day event", () => {
    expect(checkDraft(draft({ title: "  Dentist ", start: "09:00", note: " " }))).toEqual({ fields: { title: "Dentist", date: "2026-12-19" } });
    expect(checkDraft(draft({ allDay: false, start: "09:00", end: "09:30", note: "Bring the card" }))).toEqual({
      fields: { title: "Dentist", date: "2026-12-19", start: "09:00", end: "09:30", note: "Bring the card" },
    });
    expect(checkDraft(draft({ allDay: false, start: "09:00" }))).toEqual({ fields: { title: "Dentist", date: "2026-12-19", start: "09:00" } });
  });

  it("says what is wrong", () => {
    const problem = (d: Draft) => ("problem" in checkDraft(d) ? (checkDraft(d) as { problem: { key: string } }).problem.key : null);
    expect(problem(draft({ title: " " }))).toBe("titleEmpty");
    expect(problem(draft({ title: "x".repeat(201) }))).toBe("titleLong");
    expect(problem(draft({ date: "19/12/2026" }))).toBe("dateBad");
    expect(problem(draft({ allDay: false, start: "9" }))).toBe("timeBad");
    expect(problem(draft({ allDay: false, end: "10:00" }))).toBe("startMissing");
    expect(problem(draft({ allDay: false, start: "10:00", end: "09:00" }))).toBe("endBeforeStart");
    expect(problem(draft({ note: "n".repeat(2001) }))).toBe("noteLong");
  });

  it("drafts an existing event", () => {
    expect(draftOf({ id: "a", title: "A", date: "2026-12-19", start: "09:00" })).toEqual({
      title: "A", date: "2026-12-19", allDay: false, start: "09:00", end: "", note: "",
    });
    expect(draftOf({ id: "a", title: "A", date: "2026-12-19", note: "n" }).allDay).toBe(true);
  });
});

describe("words and dates", () => {
  it("writes dates, weekdays and times in the locale", () => {
    const en = strings("en-US");
    expect(en.month("2026-12")).toBe("December 2026");
    expect(en.longDay("2026-12-19")).toBe("Saturday, December 19, 2026");
    expect(en.shortDay("2026-12-19")).toBe("Sat, Dec 19");
    expect(en.dayNumber("2026-12-09")).toBe("9");
    expect(en.weekdays(0)).toEqual(["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]);
    expect(en.weekdays(1)[0]).toBe("Mon");
    expect(en.time("13:05")).toBe("1:05 PM");
    const fr = strings("fr-FR");
    expect(fr.month("2026-12")).toBe("décembre 2026");
    expect(fr.time("13:05")).toBe("13:05");
    expect(fr.weekdays(1)[0]).toBe("lun.");
  });

  it("says when an event happens, and a form problem in words", () => {
    const s = strings("en-GB");
    expect(s.when({ id: "a", title: "A", date: "2026-12-19" })).toBe("All day");
    expect(s.when({ id: "a", title: "A", date: "2026-12-19", start: "09:00" })).toBe("9:00");
    expect(s.when({ id: "a", title: "A", date: "2026-12-19", start: "09:00", end: "10:30" })).toBe("9:00 – 10:30");
    expect(s.problem({ key: "timeBad", time: "9h" })).toBe("9h is not a time written HH:MM, from 00:00 to 23:59.");
    expect(s.plural("dayEvents", 1, { date: "D" })).toBe("D, 1 event");
    expect(s.plural("dayEvents", 2, { date: "D" })).toBe("D, 2 events");
  });
});

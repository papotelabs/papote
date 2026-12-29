// The checks on what the backend answers and on the event form (views/model.ts), and the words
// and date formats (views/strings.ts).

import { describe, expect, it } from "vitest";
import { byDay, checkDraft, draftOf, emptyDraft, isEvent, isRepeat, occurrenceKey, readListed, type CalendarEvent, type Draft } from "../views/model.ts";
import { strings } from "../views/strings.ts";

const draft = (over: Partial<Draft> = {}): Draft => ({ ...emptyDraft("2026-12-19"), title: "Dentist", ...over });

describe("answers from the backend", () => {
  it("keeps the events of the right shape", () => {
    expect(isEvent({ id: "a", title: "A", date: "2026-12-19", start: "09:00" })).toBe(true);
    expect(isEvent({ id: "a", title: "A", date: "2026-12-32" })).toBe(false);
    expect(isEvent({ id: "a", title: "A", date: "2026-12-19", note: 3 })).toBe(false);
    expect(isEvent(null)).toBe(false);
    const listed = readListed({ events: [{ id: "a", title: "A", date: "2026-12-19" }, { junk: true }], problem: null });
    expect(listed).toEqual({ events: [{ id: "a", title: "A", date: "2026-12-19" }], more: 0, problem: null });
    expect(readListed({ events: [], problem: "bad" })?.problem).toBe("bad");
    // How many later events the backend left out; anything else is none.
    expect(readListed({ events: [], more: 12 })?.more).toBe(12);
    for (const more of [-1, 1.5, "3", null, Infinity]) expect(readListed({ events: [], more })?.more).toBe(0);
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

  it("says what is wrong with each field, all at once", () => {
    const problem = (d: Draft) => {
      const c = checkDraft(d);
      return "problems" in c ? Object.values(c.problems)[0]?.key : null;
    };
    expect(checkDraft(draft({ title: "", date: "", allDay: false, start: "", end: "x", note: "n".repeat(2001) }))).toEqual({
      problems: { title: { key: "titleEmpty" }, date: { key: "dateBad" }, start: { key: "startMissing" }, end: { key: "timeBad" }, note: { key: "noteLong", max: 2000 } },
    });
    expect(problem(draft({ allDay: false, start: "09:00", end: "9" }))).toBe("timeBad");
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
      title: "A", date: "2026-12-19", allDay: false, start: "09:00", end: "", note: "", every: "", interval: 1, ends: "never", until: "", count: null,
    });
    expect(draftOf({ id: "a", title: "A", date: "2026-12-19", note: "n" }).allDay).toBe(true);
    // A day of a repeating event drafts the whole event: its first day and its rule.
    const weekly = { id: "w", title: "W", date: "2026-12-21", first: "2026-12-07", repeat: { every: "weekly", interval: 2, until: "2027-03-01" } } as const;
    expect(draftOf(weekly)).toMatchObject({ date: "2026-12-07", every: "weekly", interval: 2, ends: "until", until: "2027-03-01", count: null });
    expect(draftOf({ ...weekly, repeat: { every: "daily", count: 3 } })).toMatchObject({ every: "daily", interval: 1, ends: "count", count: 3 });
    expect(draftOf({ ...weekly, repeat: { every: "yearly" } })).toMatchObject({ ends: "never" });
  });
});

describe("repeating events", () => {
  it("reads a rule from the backend, and keys each day apart", () => {
    const e: CalendarEvent = { id: "w", title: "W", date: "2026-12-21", first: "2026-12-07", repeat: { every: "weekly", count: 3 } };
    expect(isEvent(e)).toBe(true);
    expect(occurrenceKey(e)).toBe('["w","2026-12-21"]');
    expect(occurrenceKey({ id: "a", title: "A", date: "2026-12-21" })).toBe('["a",null]');
    // No id spells another event's key, whatever it holds.
    for (const id of ["w@2026-12-21", '["w","2026-12-21"]', 'w","2026-12-21']) {
      expect(occurrenceKey({ id, title: "Other", date: "2026-12-21" })).not.toBe(occurrenceKey(e));
    }
    expect(isEvent({ ...e, first: "soon" })).toBe(false);
    for (const repeat of [{ every: "hourly" }, { every: "daily", interval: 0 }, { every: "daily", count: 1.5 }, { every: "daily", until: "x" }, "daily", null]) {
      expect(isRepeat(repeat)).toBe(false);
    }
    expect(isRepeat({ every: "yearly", interval: 99, until: "2030-01-01" })).toBe(true);
  });

  it("sends the rule, or what is wrong with it; one day alone sends none", () => {
    const base = { fields: { title: "Dentist", date: "2026-12-19" } };
    expect(checkDraft(draft({ every: "weekly" }))).toEqual({ fields: { ...base.fields, repeat: { every: "weekly" } } });
    expect(checkDraft(draft({ every: "weekly" }), false)).toEqual(base);
    expect(checkDraft(draft({ every: "monthly", interval: 2, ends: "until", until: "2027-06-19" }))).toEqual({
      fields: { ...base.fields, repeat: { every: "monthly", interval: 2, until: "2027-06-19" } },
    });
    expect(checkDraft(draft({ every: "daily", ends: "count", count: 5, until: "2027-01-01" }))).toEqual({
      fields: { ...base.fields, repeat: { every: "daily", count: 5 } },
    });
    const problem = (d: Draft) => {
      const c = checkDraft(d);
      return "problems" in c ? Object.values(c.problems)[0]?.key : null;
    };
    expect(checkDraft(draft({ every: "daily", interval: 0, ends: "count", count: 0 }))).toEqual({
      problems: { interval: { key: "intervalBad", max: 99 }, count: { key: "countBad", max: 999 } },
    });
    expect(problem(draft({ every: "daily", interval: null }))).toBe("intervalBad");
    expect(problem(draft({ every: "daily", interval: 100 }))).toBe("intervalBad");
    expect(problem(draft({ every: "daily", ends: "until", until: "" }))).toBe("untilBad");
    expect(problem(draft({ every: "daily", ends: "until", until: "2026-12-18" }))).toBe("untilBefore");
    expect(problem(draft({ every: "daily", ends: "count", count: null }))).toBe("countBad");
    expect(problem(draft({ every: "daily", ends: "count", count: 1000 }))).toBe("countBad");
  });

  it("says how an event repeats, and a range of days", () => {
    const s = strings("en-US");
    expect(s.repeat({ every: "weekly" })).toBe("Every week");
    expect(s.repeat({ every: "weekly", interval: 2, until: "2027-01-02" })).toBe("Every 2 weeks, until Sat, Jan 2");
    expect(s.repeat({ every: "monthly", count: 1 })).toBe("Every month, once");
    expect(s.repeat({ every: "yearly", count: 4 })).toBe("Every year, 4 times");
    expect(s.problem({ key: "countBad", max: 999 })).toBe("Enter a number of times from 1 to 999.");
    // Intl puts thin spaces around the dash: compared with plain spaces.
    const range = (a: string, b: string) => s.dayRange(a, b).replace(/\s/gu, " ");
    expect(range("2026-12-13", "2026-12-19")).toBe("Dec 13 – 19, 2026");
    expect(range("2026-12-27", "2027-01-02")).toBe("Dec 27, 2026 – Jan 2, 2027");
    // A runtime without formatRange joins the two days.
    const plain = Intl.DateTimeFormat.prototype.formatRange;
    Object.defineProperty(Intl.DateTimeFormat.prototype, "formatRange", { value: undefined, configurable: true, writable: true });
    try {
      expect(strings("en-US").dayRange("2026-12-13", "2026-12-19")).toBe("Dec 13, 2026 – Dec 19, 2026");
    } finally {
      Object.defineProperty(Intl.DateTimeFormat.prototype, "formatRange", { value: plain, configurable: true, writable: true });
    }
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
    expect(s.when({ id: "a", title: "A", date: "2026-12-19", start: "09:00" })).toBe("09:00");
    // One range as Intl writes it, its spaces as plain ones.
    expect(s.when({ id: "a", title: "A", date: "2026-12-19", start: "09:00", end: "10:30" })).toBe("09:00–10:30");
    expect(strings("en-US").when({ id: "a", title: "A", date: "2026-12-19", start: "09:00", end: "09:30" }).replace(/\s/gu, " ")).toBe("9:00 – 9:30 AM");
    expect(s.problem({ key: "timeBad" })).toBe("Enter a time of day.");
    expect(s.plural("dayEvents", 1, { date: "D" })).toBe("D, 1 event");
    expect(s.plural("dayEvents", 2, { date: "D" })).toBe("D, 2 events");
  });
});

// Day arithmetic (views/dates.ts): days as `YYYY-MM-DD` text, months, the grid of a month, and
// the week's first day from the locale.

import { afterEach, describe, expect, it, vi } from "vitest";
import {
  addDays, addMonths, daysInMonth, firstOf, isDay, isTime, lastOf, monthGrid, monthOf, pageDay, sameDayIn, today, weekStart, weekday,
} from "../views/dates.ts";

describe("days", () => {
  it("checks a day as the backend does", () => {
    for (const good of ["2026-12-19", "2024-02-29", "2000-02-29", "1000-01-01"]) expect(isDay(good)).toBe(true);
    for (const bad of ["2026-2-19", "2026-13-01", "2026-04-31", "2023-02-29", "1900-02-29", "0999-12-31", "2026-12-00", "x"]) {
      expect(isDay(bad)).toBe(false);
    }
    expect(isTime("00:00") && isTime("23:59")).toBe(true);
    expect(isTime("24:00") || isTime("9:00") || isTime("12:60")).toBe(false);
  });

  it("counts across months, years and leap days", () => {
    expect(addDays("2026-12-31", 1)).toBe("2027-01-01");
    expect(addDays("2024-03-01", -1)).toBe("2024-02-29");
    expect(addDays("2026-03-28", 2)).toBe("2026-03-30");
    expect(daysInMonth(2026, 2)).toBe(28);
    expect(weekday("2026-12-19")).toBe(6);
    expect(monthOf("2026-12-19")).toBe("2026-12");
    expect(addMonths("2026-12", 1)).toBe("2027-01");
    expect(addMonths("2026-01", -1)).toBe("2025-12");
    expect(firstOf("2026-02")).toBe("2026-02-01");
    expect(lastOf("2024-02")).toBe("2024-02-29");
    expect(sameDayIn("2026-01-31", "2026-02")).toBe("2026-02-28");
    expect(sameDayIn("2026-01-15", "2026-02")).toBe("2026-02-15");
  });

  it("pages by a month or a year, by a week or a month, a day the month lacks becoming its last", () => {
    // The month: Page by a month, Shift+Page by a year.
    expect(pageDay("2026-01-31", 1, false, false)).toBe("2026-02-28");
    expect(pageDay("2024-01-31", 1, false, false)).toBe("2024-02-29");
    expect(pageDay("2026-03-31", -1, false, false)).toBe("2026-02-28");
    expect(pageDay("2026-12-19", 1, false, false)).toBe("2027-01-19");
    expect(pageDay("2024-02-29", 1, true, false)).toBe("2025-02-28");
    expect(pageDay("2026-12-19", -1, true, false)).toBe("2025-12-19");
    // The week: Page by a week, the same weekday; Shift+Page by a month.
    expect(pageDay("2026-12-30", 1, false, true)).toBe("2027-01-06");
    expect(pageDay("2026-12-03", -1, false, true)).toBe("2026-11-26");
    expect(pageDay("2026-10-31", 1, true, true)).toBe("2026-11-30");
    expect(pageDay("2026-01-15", -1, true, true)).toBe("2025-12-15");
  });

  it("takes today from the local clock", () => {
    expect(today(new Date(2026, 11, 19, 23, 59))).toBe("2026-12-19");
    expect(today(new Date(2026, 0, 1, 0, 0))).toBe("2026-01-01");
  });
});

describe("the month grid", () => {
  it("runs in whole weeks from the week's first day", () => {
    const monday = monthGrid("2026-12", 1);
    expect(monday[0]).toBe("2026-11-30");
    expect(monday.at(-1)).toBe("2027-01-03");
    expect(monday.length).toBe(35);
    const sunday = monthGrid("2026-12", 0);
    expect(sunday[0]).toBe("2026-11-29");
    expect(sunday.at(-1)).toBe("2027-01-02");
    // February 2026 starts on a Sunday and has four weeks.
    expect(monthGrid("2026-02", 0)).toHaveLength(28);
    expect(monthGrid("2026-02", 6)[0]).toBe("2026-01-31");
  });
});

describe("the week's first day", () => {
  afterEach(() => vi.restoreAllMocks());

  it("follows the locale's region", () => {
    expect(weekStart("en-US")).toBe(0);
    expect(weekStart("fr-FR")).toBe(1);
    expect(weekStart("en-GB")).toBe(1);
    expect(weekStart("ar-EG")).toBe(6);
    expect(weekStart("not a locale!")).toBe(0);
  });

  it("uses the region table when the runtime has no week info", () => {
    const proto = Intl.Locale.prototype as unknown as Record<string, unknown>;
    const had = Object.getOwnPropertyDescriptor(proto, "getWeekInfo");
    const hadOld = Object.getOwnPropertyDescriptor(proto, "weekInfo");
    Object.defineProperty(proto, "getWeekInfo", { value: undefined, configurable: true });
    Object.defineProperty(proto, "weekInfo", { get: () => undefined, configurable: true });
    try {
      expect(weekStart("en-US")).toBe(0);
      expect(weekStart("de-DE")).toBe(1);
      expect(weekStart("fa-AF")).toBe(6);
    } finally {
      if (had) Object.defineProperty(proto, "getWeekInfo", had);
      else delete proto.getWeekInfo;
      if (hadOld) Object.defineProperty(proto, "weekInfo", hadOld);
      else delete proto.weekInfo;
    }
  });

  it("falls back to Monday when the locale cannot be read", () => {
    vi.spyOn(Intl, "Locale").mockImplementation(function refuse() {
      throw new RangeError("bad");
    });
    expect(weekStart("en-US")).toBe(1);
  });

  it("ignores week info that throws or is out of range", () => {
    const proto = Intl.Locale.prototype as unknown as Record<string, unknown>;
    const had = Object.getOwnPropertyDescriptor(proto, "getWeekInfo");
    Object.defineProperty(proto, "getWeekInfo", {
      value: () => {
        throw new Error("no");
      },
      configurable: true,
    });
    try {
      expect(weekStart("en-US")).toBe(0);
      Object.defineProperty(proto, "getWeekInfo", { value: () => ({ firstDay: 9 }), configurable: true });
      expect(weekStart("fr-FR")).toBe(1);
    } finally {
      if (had) Object.defineProperty(proto, "getWeekInfo", had);
      else delete proto.getWeekInfo;
    }
  });
});

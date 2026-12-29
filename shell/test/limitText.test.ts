// A table-driven limit field's numbers as words (ui/settings/limitText.ts): 0 on a field where it
// means "no limit" is worded so, never as a count; 1 takes the singular.

import { describe, expect, it } from "vitest";
import { claudeField } from "../src/state/claudeSettings";
import { limitRange, limitUnit, unitColumn } from "../src/ui/settings/limitText";

const processes = claudeField("claudeMaxProcesses");
const minutes = claudeField("claudeIdleMinutes");

describe("limitUnit", () => {
  it("says no limit for 0, the singular for 1, the plural for several", () => {
    expect(limitUnit(processes, "0")).toBe("processes (no limit)");
    expect(limitUnit(processes, " 0 ")).toBe("processes (no limit)");
    expect(limitUnit(processes, "1")).toBe("process");
    expect(limitUnit(processes, "4")).toBe("processes");
  });
  it("keeps the plural for an empty field or what is not a number", () => {
    expect(limitUnit(processes, "")).toBe("processes");
    expect(limitUnit(processes, "abc")).toBe("processes");
  });
  it("gives 0 no meaning on a field that has none for it", () => {
    expect(limitUnit(minutes, "0")).toBe("minutes");
    expect(limitUnit(minutes, "1")).toBe("minute");
    expect(limitUnit(minutes, "10")).toBe("minutes");
  });
});

describe("unitColumn", () => {
  it("fits a card's longest unit, never narrower than every card's 5.5rem", () => {
    expect(unitColumn([minutes, processes])).toBe("max(5.5rem, 20ch)");
    expect(unitColumn([minutes])).toBe("max(5.5rem, 7ch)");
    expect(unitColumn([])).toBe("max(5.5rem, 0ch)");
  });
});

describe("limitRange", () => {
  it("words the range and the default of a plain field", () => {
    expect(limitRange(minutes)).toBe("1 to 240. Default 10.");
  });
  it("says what 0 means, and the default in words when it is 0", () => {
    expect(limitRange(processes)).toBe("0 for no limit, or 1 to 16. Default: no limit.");
  });
  it("keeps a default that is a count as a number", () => {
    expect(limitRange({ ...processes, default: 4 })).toBe("0 for no limit, or 1 to 16. Default: 4.");
  });
});

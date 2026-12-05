import { describe, expect, it } from "vitest";
import { atEnd, clockFormat } from "../src/log/follow";

describe("atEnd", () => {
  it("is true for a log that does not scroll (empty or short, e.g. after clear)", () => {
    expect(atEnd({ top: 0, client: 400, scrollHeight: 44 }, 22)).toBe(true);
    expect(atEnd({ top: 0, client: 400, scrollHeight: 400 }, 22)).toBe(true);
  });
  it("is true within one row of the end, false when scrolled back", () => {
    expect(atEnd({ top: 600, client: 400, scrollHeight: 1000 }, 22)).toBe(true);
    expect(atEnd({ top: 580, client: 400, scrollHeight: 1000 }, 22)).toBe(true);
    expect(atEnd({ top: 500, client: 400, scrollHeight: 1000 }, 22)).toBe(false);
  });
});

describe("clockFormat", () => {
  const at = new Date(2026, 10, 24, 16, 37, 15).getTime();
  it("draws 24-hour HH:mm:ss in English", () => {
    expect(clockFormat("en-US").format(at)).toBe("16:37:15");
  });
  it("keeps two digits and 00 at midnight, never 24", () => {
    const midnight = new Date(2026, 10, 24, 0, 5, 9).getTime();
    expect(clockFormat("en-US").format(midnight)).toBe("00:05:09");
    expect(clockFormat("en-GB").format(midnight)).toBe("00:05:09");
  });
});

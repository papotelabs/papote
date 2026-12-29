import { describe, expect, it } from "vitest";
import { atEnd } from "../src/log/follow";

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

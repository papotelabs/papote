// The runs of one character at a text's ends (state/charRuns.ts), counted without a regular
// expression: what `/x+$/` and `/^x+/` matched, a long run included.

import { describe, expect, it } from "vitest";
import { leadingRun, trailingRun } from "../src/state/charRuns";

describe("the runs at a text's ends", () => {
  it("counts the character at the start and at the end alone", () => {
    expect(trailingRun("abc==", "=")).toBe(2);
    expect(leadingRun("  ab  ", " ")).toBe(2);
    expect(trailingRun("a=b", "=")).toBe(0);
    expect(leadingRun("a  ", " ")).toBe(0);
  });

  it("counts nothing in an empty text, and the whole of a text made of the character", () => {
    expect(trailingRun("", "=")).toBe(0);
    expect(leadingRun("", " ")).toBe(0);
    expect(trailingRun("===", "=")).toBe(3);
    expect(leadingRun("   ", " ")).toBe(3);
  });

  it("counts that character only: no other white space, no newline", () => {
    expect(trailingRun("a \u00a0", " ")).toBe(0);
    expect(trailingRun("a \n", " ")).toBe(0);
    expect(leadingRun("\t a", " ")).toBe(0);
    expect(leadingRun("\u3000a", " ")).toBe(0);
    expect(trailingRun("a\n==", "=")).toBe(2);
  });

  it("counts a long run followed by something else", () => {
    const run = "=".repeat(100_000);
    expect(trailingRun(`${run}x`, "=")).toBe(0);
    expect(trailingRun(`x${run}`, "=")).toBe(100_000);
    expect(leadingRun(`${run}x`, "=")).toBe(100_000);
    expect(trailingRun(run, "=")).toBe(100_000);
  });
});

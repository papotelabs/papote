// The usage meter's reading (state/contextUse.ts): the context's share and its tone, and the
// meter's name, whole whatever the status line shows.

import { describe, expect, it } from "vitest";
import { contextUse, formatShare, meterName, usageTone } from "../src/state/contextUse";

describe("the context's use", () => {
  it("is nothing before a model call has reported a size", () => {
    expect(contextUse({})).toBeNull();
    expect(contextUse({ contextTokens: 0, contextWindow: 200_000 })).toBeNull();
  });

  it("is a share of the window once one is reported, else tokens alone", () => {
    const use = contextUse({ contextTokens: 68_212, contextWindow: 200_000 });
    expect(use?.tokens).toBe(68_212);
    expect(use?.window).toBe(200_000);
    expect(use?.percent).toBeCloseTo(34.106);
    expect(contextUse({ contextTokens: 84_000 })).toEqual({ tokens: 84_000, window: null, percent: null });
    expect(contextUse({ contextTokens: 84_000, contextWindow: 0 })?.window).toBeNull();
  });

  it("says whole percents, never 0% for a context that holds something", () => {
    expect(formatShare(0.4)).toBe("<1%");
    expect(formatShare(34.1)).toBe("34%");
    expect(formatShare(100)).toBe("100%");
  });

  it("warns from 80% and alarms from 95%", () => {
    expect(usageTone(null)).toBe("neutral");
    expect(usageTone(79.9)).toBe("neutral");
    expect(usageTone(80)).toBe("warning");
    expect(usageTone(94.9)).toBe("warning");
    expect(usageTone(95)).toBe("danger");
  });
});

describe("the meter's name", () => {
  it("says the cost, whether it is an estimate, and the context, then what a press does", () => {
    expect(meterName("$4.50", true, { tokens: 68_212, window: 200_000, percent: 34.1 })).toBe("Cost $4.50, an estimate, context 34% full. Show the details");
    expect(meterName("$0.00", false, null)).toBe("Cost $0.00. Show the details");
    expect(meterName("$0.08", false, { tokens: 84_000, window: null, percent: null })).toBe("Cost $0.08, context 84k tokens. Show the details");
    // A subscription's share of the plan's 5-hour window, as the header gives it.
    expect(meterName("5 %", false, null)).toBe("Cost 5 %. Show the details");
  });
});

import { describe, expect, it } from "vitest";
import type { Card } from "@bindings/Card";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import { modelPicks, offered, parsePick, settledLine, turnFailedTitle } from "../src/state/turnFailedStrings";

type Rec = Extract<Card, { kind: "turn-failed" }>;

const options = {
  providers: [{ id: "anthropic", label: "Anthropic", kind: "api", reason: null, defaultModel: "m1", models: [{ id: "m1", label: "Model One", takesEffort: true }] }],
} as unknown as ChoiceOptions;

function card(status: string, outcome: unknown): Rec {
  return { status, outcome, data: { reason: "other", provider: "anthropic", model: "m1" } } as unknown as Rec;
}

describe("settledLine", () => {
  it("is null while pending", () => { expect(settledLine(card("pending", null), options)).toBeNull(); });
  it("reads stopped", () => { expect(settledLine(card("expired", { choice: "stopped" }), options)?.text).toBe("■ You stopped the turn"); });
  it("names the model switched to", () => {
    expect(settledLine(card("answered", { choice: "switched", model: "m1" }), options)?.text).toContain("Model One");
  });
  it("reads resumed, and retried in the button's words", () => {
    expect(settledLine(card("answered", { choice: "resumed" }), options)?.text).toContain("resumed");
    expect(settledLine(card("answered", { choice: "retried" }), options)?.text).toBe("✓ You tried again · the turn went on");
  });
  it("shows a plain expiry as expired, not stopped", () => {
    const line = settledLine(card("expired", null), options);
    expect(line?.text).toContain("expired");
    expect(line?.text).not.toContain("stopped");
  });
});

describe("offered", () => {
  it("interrupted: resume only", () => { expect(offered("interrupted")).toEqual({ resume: true, retry: false, switchModel: false, compact: false }); });
  it("context-full: stop and compact, switch, no retry", () => {
    expect(offered("context-full")).toEqual({ resume: false, retry: false, switchModel: true, compact: true });
  });
  it("no-tier-mapped: switch and stop, no retry (the core refuses it)", () => {
    expect(offered("no-tier-mapped")).toEqual({ resume: false, retry: false, switchModel: true, compact: false });
  });
  it("others: retry and switch", () => { expect(offered("rate-limit")).toEqual({ resume: false, retry: true, switchModel: true, compact: false }); });
});

describe("the title", () => {
  it("says why the turn stopped, by reason", () => {
    expect(turnFailedTitle("context-full")).toBe("The conversation is too long for the model");
    expect(turnFailedTitle("rate-limit")).toBe("Rate limit reached");
    expect(turnFailedTitle("authentication")).toBe("The provider refused the sign-in");
    expect(turnFailedTitle("other")).toBe("The model call failed");
  });
  it("reads a reason it does not know, or a catalogue key that is no reason, as a failed call", () => {
    expect(turnFailedTitle("something-new")).toBe("The model call failed");
    expect(turnFailedTitle("x")).toBe("The model call failed");
  });
});

describe("model picks", () => {
  it("lists and parses", () => {
    const [p] = modelPicks(options);
    expect(p && parsePick(p.value)).toEqual({ provider: "anthropic", model: "m1" });
    expect(modelPicks(null)).toEqual([]);
  });
});

import { describe, expect, it } from "vitest";
import { offeredSuggestion } from "../src/ui/dock/suggestion";

const conv = (over: { state?: "your-turn" | "working" | "needs-you" | "done" | "ended"; nextMessage?: string }) =>
  ({ id: "c_1", state: over.state ?? "your-turn", nextMessage: over.nextMessage }) as Parameters<typeof offeredSuggestion>[0];

describe("the suggested next message", () => {
  it("is offered on the person's turn while the box is empty", () => {
    expect(offeredSuggestion(conv({ nextMessage: " Run the tests " }), "", undefined)).toBe("Run the tests");
    expect(offeredSuggestion(conv({ state: "done", nextMessage: "Go on" }), "  ", undefined)).toBe("Go on");
  });

  it("is not offered without one, while working, with text typed, or once hidden", () => {
    expect(offeredSuggestion(conv({}), "", undefined)).toBeNull();
    expect(offeredSuggestion(conv({ nextMessage: "  " }), "", undefined)).toBeNull();
    expect(offeredSuggestion(conv({ state: "working", nextMessage: "Go on" }), "", undefined)).toBeNull();
    expect(offeredSuggestion(conv({ nextMessage: "Go on" }), "my own", undefined)).toBeNull();
    expect(offeredSuggestion(conv({ nextMessage: "Go on" }), "", "Go on")).toBeNull();
  });

  it("shows again when a new suggestion replaces the hidden one", () => {
    expect(offeredSuggestion(conv({ nextMessage: "Commit it" }), "", "Go on")).toBe("Commit it");
  });
});

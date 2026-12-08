import { describe, expect, it } from "vitest";
import { agentOrAssistant, cvt, titleOrUntitled } from "../src/state/conversationStrings";

describe("titleOrUntitled", () => {
  it("names an empty or blank title Untitled conversation", () => {
    expect(titleOrUntitled("")).toBe("Untitled conversation");
    expect(titleOrUntitled("   ")).toBe("Untitled conversation");
  });
  it("keeps a real title, trimmed", () => {
    expect(titleOrUntitled(" Fix the build ")).toBe("Fix the build");
  });
});

describe("agentOrAssistant", () => {
  it("falls back to the Assistant when there is no agent name", () => {
    expect(agentOrAssistant(null)).toBe("the Assistant");
    expect(agentOrAssistant(undefined)).toBe("the Assistant");
    expect(agentOrAssistant("  ")).toBe("the Assistant");
  });
  it("uses the agent's name", () => {
    expect(agentOrAssistant("Reviewer")).toBe("Reviewer");
  });
});

describe("cvt", () => {
  it("fills the agent into the card and composer words", () => {
    expect(cvt("card.askedBy", { agent: "Reviewer" })).toBe("asked by Reviewer");
    expect(cvt("card.noteReach", { agent: "Reviewer" })).toBe("This gives Reviewer access it doesn't have yet.");
    expect(cvt("card.onlyYou", { agent: "Reviewer" })).toBe("Only you can answer; Reviewer waits.");
    expect(cvt("composer.reply", { agent: "the Assistant" })).toBe("Reply to the Assistant…");
  });
});

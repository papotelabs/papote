// The card of a CLI that is found (`@papote/plugin/provider`): usable or not, looked for again or not.

import { describe, expect, it, vi } from "vitest";

vi.stubGlobal("postMessage", () => undefined);
vi.stubGlobal("addEventListener", () => undefined);

const { createStrings, fact, foundCli } = await import("../src/provider/index.js");

const EN = {
  cliHeading: "The CLI", found: "Installed", unusable: "Cannot be used", lookingAgain: "Looking again…",
  problem: "It answered: {problem}", cliSub: "Papote's settings of it: {providers}", justNow: "just now",
} as const;
const s = createStrings<keyof typeof EN, never>("en", EN, { en: EN });
const tags = (node: ReturnType<typeof foundCli>) => node.children.map((c) => (c.kind === "element" ? c.tag : c.kind));

describe("the card of a CLI that is found", () => {
  it("shows its facts, then where Papote's settings of it are", () => {
    const card = foundCli(s, [fact("Version", "1.2.3", true)], { problem: null, looking: false });
    expect(tags(card)).toEqual(["ui-row", "ui-kv", "ui-text"]);
    const text = JSON.stringify(card);
    expect(text).toContain("Installed");
    expect(text).toContain("1.2.3");
    expect(text).toContain("papote:settings/agents/providers");
    expect(text).not.toContain("Cannot be used");
  });

  it("says what is wrong instead, as one sentence, and that it is looked for again", () => {
    const card = foundCli(s, [], { problem: "too old", looking: true });
    expect(tags(card)).toEqual(["ui-row", "ui-kv", "ui-spinner", "ui-text"]);
    const text = JSON.stringify(card);
    expect(text).toContain("Cannot be used");
    expect(text).toContain("It answered: too old.");
    expect(text).not.toContain("papote:settings");
  });

  it("draws a fact from a text or from a sentence's children, in mono only when asked", () => {
    expect(fact("Program", "gemini").props).toEqual({ label: "Program" });
    expect(fact("Program", "gemini", true).props).toEqual({ label: "Program", mono: true });
    expect(JSON.stringify(fact("Settings", s.rich("cliSub", { providers: "here" })))).toContain("here");
  });
});

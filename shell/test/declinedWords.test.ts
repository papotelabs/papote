// A declined card's settled line names what was declined: the question card its questions, by
// their headers (state/cardStrings.ts), the link-mcp card its server (ui/cards/linkMcpWords.ts).

import { describe, expect, it } from "vitest";
import { questionsDismissed } from "../src/state/cardStrings";
import { lmc } from "../src/ui/cards/linkMcpWords";

const q = (header: string, question = "Which one?") => ({ header, question });

describe("questionsDismissed", () => {
  it("names the questions by their headers", () => {
    expect(questionsDismissed([q("Layout"), q("Checks"), q("Ship")])).toBe("You dismissed: Layout, Checks, and Ship");
    expect(questionsDismissed([q("Ship")])).toBe("You dismissed: Ship");
  });
  it("names a question without a header by its text, cut", () => {
    expect(questionsDismissed([q(" ", "Ship it now?")])).toBe("You dismissed: Ship it now?");
    const long = questionsDismissed([q("", "w".repeat(80))]);
    expect(long.endsWith("…")).toBe(true);
    expect(long.length).toBeLessThan(60);
  });
  it("counts them when none has a name", () => {
    expect(questionsDismissed([q("", " ")])).toBe("You dismissed the question");
    expect(questionsDismissed([q("", ""), q("", "")])).toBe("You dismissed the questions");
  });
});

describe("a declined link-mcp card", () => {
  it("names the server, with the reason when one was given", () => {
    expect(lmc("settled.declined", { name: "Example server" })).toBe("✕ You declined linking Example server");
    expect(lmc("settled.declinedWhy", { name: "Example server", reason: "Not now" })).toBe("✕ You declined linking Example server: “Not now”");
  });
});

import { describe, expect, it } from "vitest";
import { samePage } from "../src/state/screencast";
import { fillOf, isAgentPage, pageOf, qualityOf } from "../src/ui/plugins/browserPage";

describe("ui-browser's page prop", () => {
  it("takes the person's active tab, a numbered tab or a conversation", () => {
    expect(pageOf("person")).toBe("person");
    expect(pageOf({ tab: 3 })).toEqual({ tab: 3 });
    expect(pageOf({ tab: 0 })).toEqual({ tab: 0 });
    expect(pageOf({ conversation: "c_01ABC" })).toEqual({ conversation: "c_01ABC" });
  });

  it("falls back to the person's page for anything malformed", () => {
    for (const bad of [undefined, null, 3, "t3", {}, { tab: "3" }, { tab: -1 }, { tab: 1.5 }, { tab: Number.NaN }, { conversation: "x" }, { conversation: 4 }]) {
      expect(pageOf(bad)).toBe("person");
    }
  });

  it("treats only a conversation's page as an agent's", () => {
    expect(isAgentPage("person")).toBe(false);
    expect(isAgentPage({ tab: 2 })).toBe(false);
    expect(isAgentPage({ conversation: "c_1" })).toBe(true);
  });

  it("draws an agent's page to the box's width, and the person's tabs whole as before", () => {
    expect(fillOf({ conversation: "c_1" })).toBe("width");
    expect(fillOf("person")).toBe("fit");
    expect(fillOf({ tab: 2 })).toBe("fit");
  });

  it("reads the quality as 1 to 100 or leaves it to the server", () => {
    expect(qualityOf(70)).toBe(70);
    for (const bad of [0, 101, 1.5, "70", undefined]) expect(qualityOf(bad)).toBeUndefined();
  });

  it("tells whether two owners name one page", () => {
    expect(samePage("person", "person")).toBe(true);
    expect(samePage("person", { tab: 1 })).toBe(false);
    expect(samePage({ tab: 1 }, { tab: 1 })).toBe(true);
    expect(samePage({ tab: 1 }, { tab: 2 })).toBe(false);
    expect(samePage({ tab: 1 }, { conversation: "c_1" })).toBe(false);
    expect(samePage({ conversation: "c_1" }, { tab: 1 })).toBe(false);
    expect(samePage({ conversation: "c_1" }, { conversation: "c_1" })).toBe(true);
  });
});

import { describe, expect, it } from "vitest";
import { estimateText, learnable, learnWhy, type LearnRow } from "../src/state/learnOffers";

const row = (id: string, over: Partial<LearnRow> = {}): LearnRow => ({
  id, title: id, workspace: "dev", state: "your-turn", messageCount: 4, ...over,
});

describe("learnWhy", () => {
  it("offers a finished conversation of a workspace", () => {
    expect(learnWhy(row("a"))).toBeNull();
    expect(learnWhy(row("a", { state: "done" }))).toBeNull();
    expect(learnWhy(row("a", { state: "ended" }))).toBeNull();
  });
  it("says why not", () => {
    expect(learnWhy(row("a", { workspace: null }))).toBe("in a workspace only");
    expect(learnWhy(row("a", { state: "working" }))).toBe("once its turn ends");
    expect(learnWhy(row("a", { state: "needs-you" }))).toBe("answer it first");
    expect(learnWhy(row("a", { messageCount: 0 }))).toBe("nothing to learn from yet");
  });
});

describe("learnable", () => {
  it("keeps the ones that fit", () => {
    const r = learnable([row("a"), row("b", { state: "working" }), row("c")]);
    expect(r.rows.map((x) => x.id)).toEqual(["a", "c"]);
    expect(r.why).toBeNull();
  });
  it("takes any number", () => {
    const many = learnable(Array.from({ length: 50 }, (_, i) => row(`c${String(i)}`)));
    expect(many.rows).toHaveLength(50);
    expect(many.why).toBeNull();
  });
  it("refuses two workspaces or none that fit", () => {
    expect(learnable([row("a"), row("b", { workspace: "other" })]).why).toBe("from one workspace at a time");
    expect(learnable([row("a", { state: "working" })]).why).toBe("once its turn ends");
  });
});

describe("estimateText", () => {
  it("rounds the tokens and the cost", () => {
    expect(estimateText({ tokens: 48_200, costUsd: 0.7 })).toBe("about 48k tokens · ≈ $0.70");
    expect(estimateText({ tokens: 900, costUsd: null })).toBe("about 900 tokens");
    expect(estimateText({ tokens: 2000, costUsd: 0.001 })).toBe("about 2k tokens · ≈ $0.01");
  });
});

import type { QuestionData } from "@bindings/QuestionData";
import { describe, expect, it } from "vitest";
import { formatCost, formatWhen, timeline } from "../src/state/format";
import { canSubmit, choose, chooseOther, describeAnswers, emptyDrafts, toAnswer } from "../src/state/questionForm";
import { parseRoute, workspaceHref } from "../src/state/routes";

/** The item at i, or a failed test. */
function at<T>(list: readonly T[], i: number): T {
  const item = list[i];
  if (item === undefined) throw new Error(`no item ${i}`);
  return item;
}

const data: QuestionData = {
  questions: [
    { header: "Colour", question: "Which colour?", multiSelect: false, options: [
      { label: "Violet", description: "ours" }, { label: "Teal", description: "plugins" }] },
    { header: "Tests", question: "Which cases?", multiSelect: true, options: [
      { label: "Race", description: "" }, { label: "Crash", description: "" }] },
  ],
};

describe("question form", () => {
  it("needs every question answered or dismissed", () => {
    let drafts = emptyDrafts(data);
    expect(canSubmit(drafts)).toBe(false);
    drafts = [choose(at(drafts, 0), "Violet", false), at(drafts, 1)];
    expect(canSubmit(drafts)).toBe(false);
    drafts = [at(drafts, 0), { ...at(drafts, 1), dismissed: true }];
    expect(canSubmit(drafts)).toBe(true);
  });

  it("keeps one choice for a single question and toggles several", () => {
    const d = emptyDrafts(data);
    const single = choose(choose(at(d, 0), "Violet", false), "Teal", false);
    expect(single.selected).toEqual(["Teal"]);
    const multi = choose(choose(choose(at(d, 1), "Race", true), "Crash", true), "Race", true);
    expect(multi.selected).toEqual(["Crash"]);
    const other = chooseOther(single, false);
    expect(other.selected).toEqual([]);
    expect(canSubmit([other, { ...at(d, 1), dismissed: true }])).toBe(false); // Other with no text
  });

  it("builds the answer with Other, notes and dismissals", () => {
    const d = emptyDrafts(data);
    const first = { ...chooseOther(at(d, 0), false), otherText: "  Orange ", notes: "for now" };
    const answer = toAnswer([first, { ...at(d, 1), dismissed: true }]);
    expect(answer).toEqual({
      kind: "question",
      answers: [
        { index: 0, selected: [], other: "Orange", notes: "for now", dismissed: false },
        { index: 1, selected: [], other: null, notes: null, dismissed: true },
      ],
    });
    if (answer.kind !== "question") throw new Error("kind");
    expect(describeAnswers(data, answer.answers)).toBe("Colour: “Orange” · note “for now” · Tests: dismissed");
  });
});

describe("format", () => {
  it("orders messages and cards by the time in their ids", () => {
    expect(timeline(["m_01B", "m_01D"], ["k_01C"])).toEqual(["m:m_01B", "k:k_01C", "m:m_01D"]);
  });

  it("writes costs and times as the list shows them", () => {
    expect(formatCost(210_000)).toBe("$0.21");
    expect(formatCost(4_000)).toBe("$0.004");
    expect(formatCost(0)).toBe("$0.00");
    expect(formatWhen(1_000_000, 1_000_000 + 30_000)).toBe("now");
    expect(formatWhen(0, 5 * 60_000)).toBe("5 min");
    expect(formatWhen(0, 2 * 3_600_000)).toBe("2 h");
  });
});

describe("routes", () => {
  it("reads the URL format's addresses", () => {
    expect(parseRoute("/")).toEqual({ name: "home" });
    expect(parseRoute("/w/dev")).toEqual({ name: "workspace", slug: "dev", tab: null, path: [] });
    expect(parseRoute("/w/dev/files")).toEqual({ name: "workspace", slug: "dev", tab: "files", path: [] });
    expect(parseRoute("/c/c_01JD3X9A2K")).toEqual({ name: "entry", conversation: "c_01JD3X9A2K" });
    expect(parseRoute("/w/Dev").name).toBe("not-found");
    expect(parseRoute("/c/m_01").name).toBe("not-found");
  });

  it("puts the conversation in ?c, never in the path", () => {
    expect(workspaceHref("dev", "c_01")).toBe("/w/dev?c=c_01");
    expect(workspaceHref("dev")).toBe("/w/dev");
  });
});

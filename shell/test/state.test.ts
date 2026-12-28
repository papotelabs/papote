import type { QuestionData } from "@bindings/QuestionData";
import { describe, expect, it } from "vitest";
import { formatCost, formatTime, formatTimeSeconds, formatWhen, timeline } from "../src/state/format";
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
  it("submits once any question says something, the rest unanswered", () => {
    const d = emptyDrafts(data);
    expect(canSubmit(d)).toBe(false);
    expect(canSubmit([])).toBe(false);
    expect(canSubmit([choose(at(d, 0), "Violet", false), at(d, 1)])).toBe(true);
    expect(canSubmit([at(d, 0), { ...at(d, 1), dismissed: true }])).toBe(true);
    expect(canSubmit([at(d, 0), { ...at(d, 1), notes: "why two?" }])).toBe(true);
    expect(canSubmit([at(d, 0), { ...at(d, 1), notes: "   " }])).toBe(false);
    expect(canSubmit([{ ...chooseOther(at(d, 0), false), otherText: "Orange" }, at(d, 1)])).toBe(true);
    expect(canSubmit([{ ...chooseOther(at(d, 0), false), otherText: " " }, at(d, 1)])).toBe(false); // Other with no text
    expect(canSubmit([{ ...at(d, 0), otherText: "typed then left" }, at(d, 1)])).toBe(false); // Other not chosen
  });

  it("sends a blank question as not answered, with its notes", () => {
    const d = emptyDrafts(data);
    const answer = toAnswer([{ ...at(d, 0), notes: " can it be both? " }, choose(at(d, 1), "Race", true)]);
    expect(answer).toEqual({
      kind: "question",
      answers: [
        { index: 0, selected: [], other: null, notes: "can it be both?", dismissed: false },
        { index: 1, selected: ["Race"], other: null, notes: null, dismissed: false },
      ],
    });
    if (answer.kind !== "question") throw new Error("kind");
    expect(describeAnswers(data, answer.answers)).toBe("Colour: note “can it be both?” · Tests: Race");
    const blank = toAnswer([at(d, 0), choose(at(d, 1), "Race", true)]);
    if (blank.kind !== "question") throw new Error("kind");
    expect(blank.answers[0]).toEqual({ index: 0, selected: [], other: null, notes: null, dismissed: false });
    expect(describeAnswers(data, blank.answers)).toBe("Colour: not answered · Tests: Race");
  });

  it("keeps one choice for a single question and toggles several", () => {
    const d = emptyDrafts(data);
    const single = choose(choose(at(d, 0), "Violet", false), "Teal", false);
    expect(single.selected).toEqual(["Teal"]);
    const multi = choose(choose(choose(at(d, 1), "Race", true), "Crash", true), "Race", true);
    expect(multi.selected).toEqual(["Crash"]);
    const other = chooseOther(single, false);
    expect(other.selected).toEqual([]);
    expect(other.otherOn).toBe(true);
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
  });

  it("writes times in the locale's forms, the same in every list", () => {
    const at = new Date(2026, 10, 20, 21, 46, 8).getTime();
    expect(formatWhen(at - 30_000, at, "en")).toBe("now");
    expect(formatWhen(at - 33 * 60_000, at, "en")).toBe("33 min. ago");
    expect(formatWhen(at - 2 * 3_600_000, at, "en")).toBe("2 hr. ago");
    // Older than a day: the day, or the time of day in a list under day headings (the bell).
    expect(formatWhen(at - 3 * 86_400_000, at, "en-GB")).toBe("17 Nov");
    expect(formatWhen(at - 3 * 86_400_000, at, "en-GB", true)).toBe("21:46");
    expect(formatTime(at, "en-US").replace(/\s/g, " ")).toBe("9:46 PM");
    expect(formatTimeSeconds(at, "en-US").replace(/\s/g, " ")).toBe("9:46:08 PM");
    expect(formatTimeSeconds(at, "en-GB")).toBe("21:46:08");
    // No locale given: the browser's, whatever it is.
    expect(formatTime(at)).toBe(new Intl.DateTimeFormat(undefined, { timeStyle: "short" }).format(at));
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

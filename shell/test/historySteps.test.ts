// Where the window stands in its history, for the top bar's Back and Forward.

import { describe, expect, it } from "vitest";
import { canGoBack, canGoForward, parseTop, stateWith, stepOf, stepsAfterPop, stepsAfterPush, stepsAtLoad } from "../src/state/historySteps";

describe("history steps", () => {
  it("stands at 0 with nowhere to go on a first load", () => {
    const s = stepsAtLoad(null, 7);
    expect(s).toEqual({ index: 0, top: 0 });
    expect(canGoBack(s)).toBe(false);
    expect(canGoForward(s)).toBe(false);
  });

  it("keeps its place and what is ahead across a reload", () => {
    const s = stepsAtLoad(stateWith(null, 2), 4);
    expect(s).toEqual({ index: 2, top: 4 });
    expect(canGoBack(s)).toBe(true);
    expect(canGoForward(s)).toBe(true);
    // A storage lost or behind: nothing ahead is known beyond the entry itself.
    expect(stepsAtLoad(stateWith(null, 3), null)).toEqual({ index: 3, top: 3 });
    expect(stepsAtLoad(stateWith(null, 3), 1)).toEqual({ index: 3, top: 3 });
  });

  it("goes back, forward, and drops what was ahead on a new page", () => {
    let s = stepsAtLoad(null, null);
    s = stepsAfterPush(s);
    s = stepsAfterPush(s);
    expect(s).toEqual({ index: 2, top: 2 });
    s = stepsAfterPop(s, stateWith(null, 1)).steps;
    expect(s).toEqual({ index: 1, top: 2 });
    expect(canGoBack(s) && canGoForward(s)).toBe(true);
    s = stepsAfterPop(s, stateWith(null, 0)).steps;
    expect(canGoBack(s)).toBe(false);
    expect(canGoForward(s)).toBe(true);
    s = stepsAfterPush(s);
    expect(s).toEqual({ index: 1, top: 1 });
    expect(canGoForward(s)).toBe(false);
  });

  it("takes an entry it did not make (a #fragment link) as a push", () => {
    const { steps, unmarked } = stepsAfterPop({ index: 1, top: 3 }, null);
    expect(unmarked).toBe(true);
    expect(steps).toEqual({ index: 2, top: 2 });
  });

  it("reads only its own mark, and keeps the rest of a state", () => {
    expect(stepOf({ papoteStep: 3 })).toBe(3);
    for (const bad of [null, "3", { papoteStep: -1 }, { papoteStep: 1.5 }, { papoteStep: "2" }, { other: 1 }]) expect(stepOf(bad)).toBeNull();
    expect(stateWith({ other: "x", papoteStep: 1 }, 4)).toEqual({ other: "x", papoteStep: 4 });
    expect(stateWith("not an object", 0)).toEqual({ papoteStep: 0 });
  });

  it("parses the stored furthest position strictly", () => {
    expect(parseTop("12")).toBe(12);
    for (const bad of [null, "", "-1", "1.5", "1e3", "abc", "9999999999"]) expect(parseTop(bad)).toBeNull();
  });
});

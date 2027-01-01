// @vitest-environment jsdom
// Whether an end action loses work (state/endSafety.ts): a discard with a safe title reads as it,
// not red, once its plan says `loses: false`; as declared while unknown, after a failure, or when
// it loses work; and answers are kept briefly.

import type { EndAction } from "@bindings/EndAction";
import type { EndPlan } from "@bindings/EndPlan";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { SAFETY_TTL_MS, endLoses, presentEnd, probeEndSafety, resetEndSafety, shownEnd } from "../src/state/endSafety";
import { endItem } from "../src/ui/dock/dockMenus";

const discard: EndAction = { id: "discard", title: "End and discard", danger: true, icon: "trash-2", safeTitle: "End and clean up", safeIcon: "brush" };
const merge: EndAction = { id: "merge", title: "End and merge into the current branch", icon: "git-merge" };
const planOf = (loses?: boolean): EndPlan => ({ summary: "", warnings: [], blockers: [], options: [], ...(loses === undefined ? {} : { loses }) });
const settled = () => new Promise((r) => setTimeout(r, 0));

beforeEach(resetEndSafety);

describe("presentEnd", () => {
  it("shows the safe title, icon and no danger only when the plan loses nothing", () => {
    expect(presentEnd(discard, false)).toMatchObject({ title: "End and clean up", icon: "brush", danger: false });
    expect(presentEnd(discard, true)).toBe(discard);
    expect(presentEnd(discard, undefined)).toBe(discard);
    expect(presentEnd(merge, false)).toBe(merge);
    // No safe icon: the action's own.
    const bare: EndAction = { id: "discard", title: "End and discard", danger: true, icon: "trash-2", safeTitle: "End and clean up" };
    expect(presentEnd(bare, false).icon).toBe("trash-2");
  });

  it("draws the menu item from it", () => {
    expect(endItem(presentEnd(discard, false))).toMatchObject({ icon: "brush", danger: false });
    expect(endItem(presentEnd(discard, undefined))).toMatchObject({ icon: "trash-2", danger: true });
  });
});

/** A clock that stands still at `t`. */
const at = (t: number) => () => t;

describe("probeEndSafety", () => {
  it("asks only actions with a safe title, and switches once the answer comes", async () => {
    const plan = vi.fn(() => Promise.resolve(planOf(false)));
    probeEndSafety("c", [merge, discard], null, at(1_000), plan);
    expect(plan).toHaveBeenCalledTimes(1);
    expect(plan).toHaveBeenCalledWith({ conversation: "c", action: discard, card: null });
    // Unknown until it answers: the declared words, in red.
    expect(endLoses("c", "discard")).toBeUndefined();
    expect(shownEnd("c", discard)).toBe(discard);
    await settled();
    expect(shownEnd("c", discard, 1_000).title).toBe("End and clean up");
    expect(shownEnd("other", discard, 1_000)).toBe(discard);
  });

  it("keeps the answers of a card and of a menu apart", async () => {
    probeEndSafety("c", [discard], null, at(1_000), () => Promise.resolve(planOf(false)));
    probeEndSafety("c", [discard], "k1", at(1_000), () => Promise.resolve(planOf(true)));
    await settled();
    expect(endLoses("c", "discard", null, 1_000)).toBe(false);
    expect(endLoses("c", "discard", "k1", 1_000)).toBe(true);
    expect(endLoses("c", "discard", "k2", 1_000)).toBeUndefined();
  });

  it("does not read an expired answer", async () => {
    probeEndSafety("c", [discard], null, at(1_000), () => Promise.resolve(planOf(false)));
    await settled();
    expect(endLoses("c", "discard", null, 1_000 + SAFETY_TTL_MS - 1)).toBe(false);
    expect(endLoses("c", "discard", null, 1_000 + SAFETY_TTL_MS)).toBeUndefined();
  });

  it("keeps an answer briefly, then asks again", async () => {
    const plan = vi.fn(() => Promise.resolve(planOf(true)));
    probeEndSafety("c", [discard], null, at(1_000), plan);
    probeEndSafety("c", [discard], null, at(1_001), plan);
    await settled();
    probeEndSafety("c", [discard], null, at(1_000 + SAFETY_TTL_MS - 1), plan);
    expect(plan).toHaveBeenCalledTimes(1);
    expect(shownEnd("c", discard, 1_000)).toBe(discard);
    probeEndSafety("c", [discard], null, at(1_000 + SAFETY_TTL_MS), plan);
    expect(plan).toHaveBeenCalledTimes(2);
  });

  it("counts an answer from when it came, not from when it was asked", async () => {
    let now = 1_000;
    let answer: (p: EndPlan) => void = () => undefined;
    probeEndSafety("c", [discard], null, () => now, () => new Promise<EndPlan>((resolve) => { answer = resolve; }));
    now = 1_000 + SAFETY_TTL_MS + 5;
    answer(planOf(false));
    await settled();
    expect(endLoses("c", "discard", null, now + SAFETY_TTL_MS - 1)).toBe(false);
  });

  it("keeps the declared title when the plan fails or says nothing", async () => {
    probeEndSafety("c", [discard], null, at(1_000), () => Promise.reject(new Error("down")));
    probeEndSafety("d", [discard], null, at(1_000), () => Promise.resolve(planOf()));
    await settled();
    expect(shownEnd("c", discard)).toBe(discard);
    expect(shownEnd("d", discard)).toBe(discard);
  });

  // QA: a worktree conversation with nothing to lose kept a red "End and discard…" 90 s later,
  // though its dialog said "Nothing is lost": an ask that never answered held every later one back.
  it("asks again once an ask has gone unanswered for the answer's lifetime, a late answer not overwriting the new one", async () => {
    let first: (p: EndPlan) => void = () => undefined;
    const plan = vi.fn()
      .mockImplementationOnce(() => new Promise<EndPlan>((resolve) => { first = resolve; }))
      .mockImplementation(() => Promise.resolve(planOf(false)));
    probeEndSafety("c", [discard], null, at(1_000), plan);
    probeEndSafety("c", [discard], null, at(1_000 + SAFETY_TTL_MS - 1), plan);
    expect(plan).toHaveBeenCalledTimes(1);
    probeEndSafety("c", [discard], null, at(1_000 + SAFETY_TTL_MS), plan);
    expect(plan).toHaveBeenCalledTimes(2);
    await settled();
    expect(endLoses("c", "discard", null, 1_000 + SAFETY_TTL_MS)).toBe(false);
    // The first ask answers at last, with what was true before: it is older, and dropped.
    first(planOf(true));
    await settled();
    expect(endLoses("c", "discard", null, 1_000 + SAFETY_TTL_MS)).toBe(false);
  });

  it("asks a pending card's plan through the card", () => {
    const plan = vi.fn(() => Promise.resolve(planOf(false)));
    probeEndSafety("c", [discard], "k1", at(1_000), plan);
    expect(plan).toHaveBeenCalledWith({ conversation: "c", action: discard, card: "k1" });
  });
});

// The add card's checkboxes: what is unticked at first, what a toggle does, and how the choice
// reaches the plan and the card's answer.

import type { AddPlan } from "@bindings/AddPlan";
import type { PlannedPlugin } from "@bindings/PlannedPlugin";
import type { RequestView } from "@bindings/RequestView";
import { describe, expect, it } from "vitest";
import { answerDeclined, declinedOfPlan, defaultDeclined, planDeclining, tickedCount, toggled } from "../src/state/requests";

const request = (item: string, extra: Partial<RequestView> = {}): RequestView => ({ item, words: item, size: "small", glob: false, ...extra });

const planned = (id: string, requests: RequestView[]): PlannedPlugin => ({
  id, name: id, version: "1.0.0", description: "", permissions: {} as PlannedPlugin["permissions"], unusableHere: [],
  programFlags: [], hostFlags: [], backend: null, programChecks: [], requests, tools: [], power: false,
});

describe("what is unticked", () => {
  const requests = [request("program:git"), request("program:cargo", { optional: true }), request("network:https://x.org")];

  it("starts with the optional requests", () => {
    expect(defaultDeclined(requests)).toEqual(["program:cargo"]);
    expect(defaultDeclined(undefined)).toEqual([]);
  });

  it("toggles an item on and off without repeating it", () => {
    const off = toggled([], "program:git", false);
    expect(off).toEqual(["program:git"]);
    expect(toggled(off, "program:git", false)).toEqual(["program:git"]);
    expect(toggled(off, "program:git", true)).toEqual([]);
    expect(tickedCount(requests, ["program:cargo"])).toBe(2);
  });
});

describe("what goes with Add", () => {
  const plan: AddPlan = {
    plugins: [planned("git", [request("program:git")]), planned("app", [request("program:cargo", { optional: true }), request("program:bash")])],
  };

  it("takes the optional requests of every plugin of a plan, and no plugin without one", () => {
    expect(declinedOfPlan(plan)).toEqual({ app: ["program:cargo"] });
  });

  it("sets what each plugin of the plan leaves unticked", () => {
    const next = planDeclining(plan, { app: ["program:bash"] });
    expect(next.plugins.map((p) => p.declined)).toEqual([undefined, ["program:bash"]]);
    expect(plan.plugins[1]?.declined).toBeUndefined();
    expect(planDeclining(next, {}).plugins.map((p) => p.declined)).toEqual([undefined, undefined]);
  });

  it("leaves a plugin that unticks nothing out of a card's answer", () => {
    expect(answerDeclined({ git: [], app: ["program:cargo"] })).toEqual({ app: ["program:cargo"] });
  });
});

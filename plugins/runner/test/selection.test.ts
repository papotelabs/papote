// The script list's selection (views/selection.ts): the rows a `select` leaves selected, the rows a
// menu or a key acts on, and which scripts each action applies to.

import { describe, expect, it } from "vitest";
import { asListing, type Listing } from "../views/model.ts";
import { afterSelect, entriesOf, keysOf, planOf, sameKeys, targetsOf } from "../views/selection.ts";

function script(name: string, more: Record<string, unknown> = {}): Record<string, unknown> {
  return { name, command: `run ${name}`, line: `run ${name}`, program: "run", args: [name], cwd: null, env: {}, digest: name, approval: "allowed", run: null, ...more };
}

function run(script: string, state: string): Record<string, unknown> {
  return { id: `x_${script}`, script, state, pid: 1, startedAt: 1, owner: { kind: "person" } };
}

function listing(scripts: unknown[]): Listing {
  const l = asListing({ file: { state: "read", version: "1", path: "runner.json", problem: null }, scripts, runs: [] });
  if (!l) throw new Error("not a listing");
  return l;
}

const all = listing([
  script("idle"),
  script("live", { run: run("live", "running") }),
  script("ending", { run: run("ending", "stopping") }),
  script("new", { approval: "needs-ok" }),
  { approval: "invalid", name: "broken", problem: "no command", raw: {} },
  { approval: "invalid", name: null, problem: "no name", raw: {} },
]);

describe("the selection after a select", () => {
  const keys = ["s:a", "s:b", "s:c", "s:d"];

  it("is what the shell shows", () => {
    expect(afterSelect({ index: 2, selected: ["s:a", "s:c"] }, keys)).toEqual(["s:a", "s:c"]);
  });

  it("takes the rows of a Shift range the shell did not hold, either way round", () => {
    expect(afterSelect({ index: 3, selected: ["s:b", "s:d"], anchor: 1 }, keys).sort()).toEqual(["s:b", "s:c", "s:d"]);
    expect(afterSelect({ index: 0, selected: ["s:a"], anchor: 2 }, keys).sort()).toEqual(["s:a", "s:b", "s:c"]);
  });

  it("compares two selections whatever their order", () => {
    expect(sameKeys(["s:a", "s:b"], ["s:b", "s:a"])).toBe(true);
    expect(sameKeys(["s:a"], ["s:a", "s:b"])).toBe(false);
    expect(sameKeys([], [])).toBe(true);
  });
});

describe("what a menu or a key acts on", () => {
  it("is the selection for a right-click inside it, and the row alone outside it", () => {
    expect(targetsOf(["s:a", "s:b"], "s:b", "mouse")).toEqual(["s:a", "s:b"]);
    expect(targetsOf(["s:a", "s:b"], "s:c", "mouse")).toEqual(["s:c"]);
  });

  it("is nothing for a right-click off the rows", () => {
    expect(targetsOf(["s:a"], undefined, "mouse")).toEqual([]);
  });

  it("is the selection for a key, and the focused row when nothing is selected", () => {
    expect(targetsOf(["s:a", "s:b"], "s:c", "key")).toEqual(["s:a", "s:b"]);
    expect(targetsOf([], "s:c", "key")).toEqual(["s:c"]);
    expect(targetsOf(["s:a"], undefined, "key")).toEqual(["s:a"]);
  });
});

describe("which scripts each action applies to", () => {
  const names = (entries: { name: string | null }[]) => entries.map((e) => e.name);

  it("keys every row, a script by its name folded and one with no name by its place", () => {
    expect(keysOf(all)).toEqual(["s:idle", "s:live", "s:ending", "s:new", "s:broken", "i:5"]);
    expect(names(entriesOf(all, ["i:5", "s:live"]))).toEqual(["live", null]);
  });

  it("starts what is allowed and not running, stops what runs, deletes what has a name", () => {
    const plan = planOf(all.scripts, () => false);
    expect(names(plan.start)).toEqual(["idle"]);
    expect(names(plan.live)).toEqual(["live"]);
    expect(names(plan.allow)).toEqual(["new"]);
    expect(names(plan.remove)).toEqual(["idle", "live", "ending", "new", "broken"]);
  });

  it("allows only what needs the person's OK and can run", () => {
    expect(names(planOf(all.scripts, (name) => name === "new").allow)).toEqual([]);
  });

  it("leaves out a script an action is under way for", () => {
    const plan = planOf(all.scripts, (name) => name === "idle" || name === "live");
    expect(names(plan.start)).toEqual([]);
    expect(names(plan.live)).toEqual([]);
    expect(names(plan.remove)).toEqual(["ending", "new", "broken"]);
  });
});

// The Runner's script names the scenario form offers (views/runnerScripts.ts): the backend's
// answer checked, and only the last read asked taken.

import { describe, expect, it, vi } from "vitest";
import { FakeShell } from "./fakeShell.ts";

/** A call the test answers when it chooses. */
function held(): { promise: Promise<unknown>; answer: (value: unknown) => void } {
  let answer: (value: unknown) => void = () => undefined;
  const promise = new Promise<unknown>((resolve) => { answer = resolve; });
  return { promise, answer };
}

describe("the Runner's script names", () => {
  it("keeps the names of an answer, and nothing of another shape", async () => {
    const { namesOf } = await import("../views/runnerScripts.ts");
    expect(namesOf({ names: ["dev", "", 3, "e2e"] })).toEqual(["dev", "e2e"]);
    expect(namesOf({ names: Array.from({ length: 600 }, (_, i) => `s${i}`) })).toHaveLength(500);
    for (const odd of [null, "dev", { names: "dev" }, {}]) expect(namesOf(odd)).toEqual([]);
  });

  it("takes only the last read asked, and no names when it fails", async () => {
    const answers = [held(), held(), held()];
    let nth = 0;
    const shell = new FakeShell({ runnerScripts: () => answers[nth++]!.promise });
    shell.install();
    vi.resetModules();
    const { ScriptNames } = await import("../views/runnerScripts.ts");
    const names = new ScriptNames();
    const got: (readonly string[])[] = [];
    names.read((n) => got.push(n));
    names.read((n) => got.push(n));
    answers[1]!.answer({ names: ["new"] });
    answers[0]!.answer({ names: ["old"] });
    await shell.settle();
    expect(got).toEqual([["new"]]);
    expect(names.names).toEqual(["new"]);
    names.read((n) => got.push(n));
    answers[2]!.answer(Promise.reject(new Error("not offered")));
    await shell.settle();
    expect(got.at(-1)).toEqual([]);
    expect(names.names).toEqual([]);
  });
});

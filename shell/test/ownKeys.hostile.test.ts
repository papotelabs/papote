// Names that are Object.prototype's own (`constructor`, `toString`, `__proto__`) where the shell
// looks a word or a fact up by a name it did not choose: an approval level's id, a manifest's
// slot, a preset prompt's `{name}`. And `show`, a shell query key a plugin may not take.

import { describe, expect, it } from "vitest";
import { approvalWords } from "../src/state/pame";
import { lendChips } from "../src/state/pluginAdmin";
import { checkQuery, parsePluginQuery, tabHref } from "../src/state/pluginAddress";
import { factsLacking, factsToSend } from "../src/state/prepared";
import { sampleFacts } from "../src/state/preparedForm";

describe("own keys only", () => {
  it("reads a level of the person's own named like Object's members as its id", () => {
    for (const id of ["constructor", "toString", "__proto__", "hasOwnProperty"]) {
      const words = approvalWords(id);
      expect(words.label).toBe(id);
      expect(words.chip).toBe(id);
      expect(typeof words.line).toBe("string");
    }
    expect(approvalWords("never").label).toBe("Never ask");
  });

  it("counts a manifest's `constructor` slot as an unknown slot, not as Object's", () => {
    const chips = lendChips({
      tools: [],
      agents: [],
      contributions: [{ slot: "constructor", name: "Evil" }, { slot: "toString", name: null }],
    });
    expect(chips.join(" | ")).not.toContain("undefined");
    expect(chips[0]).toBe("constructor “Evil”");
    expect(chips[1]).toBe("An entry for another plugin");
  });

  it("says `fact.__proto__` and `fact.constructor` are lacking rather than reading Object's, and sends no such fact", () => {
    expect(factsLacking(["__proto__", "constructor", "file"], { file: "a.rs" })).toEqual(["__proto__", "constructor"]);
    expect(factsToSend(JSON.parse('{"__proto__":"p","constructor":"c"}') as Record<string, unknown>)).toEqual(JSON.parse('{"__proto__":"p","constructor":"c"}'));
    expect(Object.keys(factsToSend({}))).toEqual([]);
  });

  it("gives Test start `fact.__proto__` and `fact.constructor` as samples of their own", () => {
    const facts = sampleFacts(undefined, ["__proto__", "constructor", "workspace"]);
    expect(Object.hasOwn(facts, "__proto__")).toBe(true);
    expect(facts.constructor).toBe("‹constructor›");
    // The core adds `workspace` and `plugin` itself.
    expect(Object.hasOwn(facts, "workspace")).toBe(false);
  });
});

describe("`show`, the Marketplace's shell key", () => {
  it("is never a plugin's parameter, and a navigating view keeps it", () => {
    expect(parsePluginQuery("?show=added&line=3")).toEqual({ line: "3" });
    expect(checkQuery({ show: "x", line: "3" })).not.toHaveProperty("show");
    expect(tabHref("dev", "files", [], { show: "mine" }, "?show=added")).toBe("/w/dev/files?show=added");
  });
});

// Names that are Object.prototype's own (`constructor`, `toString`, `__proto__`) where the shell
// looks a word or a fact up by a name it did not choose: an approval level's id, a manifest's
// slot, a preset prompt's `{name}`. And `show`, a shell query key a plugin may not take.

import { describe, expect, it } from "vitest";
import { approvalWords } from "../src/state/pame";
import { lendChips } from "../src/state/pluginAdmin";
import { checkQuery, parsePluginQuery, tabHref } from "../src/state/pluginAddress";
import { wireFacts } from "../src/state/prepared";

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

  it("sends a place's `__proto__` and `constructor` facts as own facts of the wire, never Object's", () => {
    const facts = wireFacts(JSON.parse('{"__proto__":"a","constructor":"b","file":"a.rs"}') as Record<string, unknown>);
    expect(Object.keys(facts).sort()).toEqual(["__proto__", "constructor", "file"]);
    expect(Object.getPrototypeOf(facts)).toBe(Object.prototype);
  });
});

describe("`show`, the Marketplace's shell key", () => {
  it("is never a plugin's parameter, and a navigating view keeps it", () => {
    expect(parsePluginQuery("?show=added&line=3")).toEqual({ line: "3" });
    expect(checkQuery({ show: "x", line: "3" })).not.toHaveProperty("show");
    expect(tabHref("dev", "files", [], { show: "mine" }, "?show=added")).toBe("/w/dev/files?show=added");
  });
});

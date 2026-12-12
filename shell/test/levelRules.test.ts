// The approval level editor's pure part: where a new rule goes, moving and changing rows, the
// words of an item, and what a workspace changes in a level.

import { describe, expect, it } from "vitest";
import type { ApprovalLevel, LevelRule } from "../src/api/levelWire";
import {
  changeRule, covers, insertionIndex, itemWords, moveRule, neverUsedNote, overrideIsEmpty, overrideOf, ruleItem, ruleLine,
  stateHere, withRule, withStateHere, withoutRule,
} from "../src/state/levelRules";

const rule = (item: string, state: LevelRule["state"] = "ask", extra: Partial<LevelRule> = {}): LevelRule => ({ item, state, ...extra });
const level = (rules: LevelRule[], everythingElse: ApprovalLevel["everythingElse"] = "allow"): ApprovalLevel => ({
  id: "mine", name: "Mine", description: "", rules, everythingElse,
});

describe("rule items", () => {
  it("takes a known kind and a target without spaces", () => {
    expect(ruleItem("program", " bash ")).toEqual({ ok: true, item: "program:bash" });
    expect(ruleItem("program", "").ok).toBe(false);
    expect(ruleItem("nope", "x").ok).toBe(false);
    expect(ruleItem("program", "a b").ok).toBe(false);
    expect(ruleItem("files.write", "${workspace}/my folder/**")).toEqual({ ok: true, item: "files.write:${workspace}/my folder/**" });
  });

  it("says what an item lets happen", () => {
    expect(itemWords("program:*")).toBe("Runs any program");
    expect(itemWords("program:cargo")).toBe("Runs cargo");
    expect(itemWords("tool:git.*")).toBe("Calls any tool of git");
    expect(itemWords("network:*")).toBe("Connects anywhere");
    expect(itemWords("plugin.grant:docker:network:https://quay.io")).toBe("Adds to docker: connects to https://quay.io");
    expect(itemWords("files.write:${workspace}/**")).toBe("Writes the workspace/**");
    expect(itemWords("nonsense")).toBe("nonsense");
  });
});

describe("where a rule goes", () => {
  it("covers: the same kind, and a glob that matches the target", () => {
    expect(covers("program:*", "program:bash")).toBe(true);
    expect(covers("program:*", "tool:git.push")).toBe(false);
    expect(covers("program:bash", "program:bash")).toBe(true);
    expect(covers("program:bash", "program:sh")).toBe(false);
    expect(covers("tool:git.*", "tool:git.push")).toBe(true);
    expect(covers("tool:git.*", "tool:docker.run")).toBe(false);
    expect(covers("network:https://*.docker.io", "network:https://hub.docker.io")).toBe(true);
    expect(covers("files.write:${workspace}/**", "files.write:${workspace}/out/a")).toBe(true);
  });

  it("goes above the first rule that would hide it", () => {
    const rules = [rule("tool:git.push"), rule("program:*"), rule("program:cargo", "allow")];
    expect(insertionIndex(rules, "program:docker")).toBe(1);
    expect(withRule(rules, rule("program:docker", "deny")).map((r) => r.item)).toEqual([
      "tool:git.push", "program:docker", "program:*", "program:cargo",
    ]);
    expect(insertionIndex(rules, "page:https://x.org")).toBe(3);
  });
});

describe("editing rows", () => {
  const rules = [rule("a:1"), rule("b:2", "ask", { onceATurn: true, size: "large" }), rule("c:3", "allow")];

  it("moves a row, clamped, and leaves the list when nothing moves", () => {
    expect(moveRule(rules, 2, 0).map((r) => r.item)).toEqual(["c:3", "a:1", "b:2"]);
    expect(moveRule(rules, 0, 99).map((r) => r.item)).toEqual(["b:2", "c:3", "a:1"]);
    expect(moveRule(rules, 1, 1)).toEqual(rules);
    expect(moveRule(rules, 7, 0)).toEqual(rules);
  });

  it("changes a row, keeping once a turn only on Ask and dropping an any-size condition", () => {
    const denied = changeRule(rules, 1, { state: "deny" });
    expect(denied[1]).toEqual({ item: "b:2", state: "deny", size: "large" });
    const any = changeRule(rules, 1, { size: "any" });
    expect(any[1]).toEqual({ item: "b:2", state: "ask", onceATurn: true });
    expect(changeRule(rules, 0, { onceATurn: true })[0]).toEqual({ item: "a:1", state: "ask", onceATurn: true });
    expect(withoutRule(rules, 0).map((r) => r.item)).toEqual(["b:2", "c:3"]);
  });

  it("writes a rule in a line", () => {
    expect(ruleLine(rule("program:*", "ask", { size: "large" }))).toBe("program:* · large only → Ask");
    expect(ruleLine(rule("tool:*", "allow"))).toBe("tool:* → Allow");
  });
});

describe("never used", () => {
  it("names the rule above that covers it", () => {
    const l = level([rule("program:*"), rule("program:cargo", "allow")]);
    const never = [{ rule: 1, covered_by: { row: "rule" as const, index: 0 } }];
    expect(neverUsedNote(l, never, 1)).toBe("Never used: program:* covers it first.");
    expect(neverUsedNote(l, never, 0)).toBeNull();
    const locked = [{ rule: 0, covered_by: { row: "locked" as const, index: 1 } }];
    expect(neverUsedNote(l, locked, 0)).toContain("deleting a workspace");
  });
});

describe("what a workspace changes", () => {
  const global = level([rule("program:*", "ask", { size: "large" }), rule("tool:*", "ask", { size: "medium-or-large" })], "allow");

  it("is the rows added at the start and the states that differ", () => {
    const merged = level(
      [rule("program:docker", "ask"), rule("program:*", "deny", { size: "large" }), rule("tool:*", "ask", { size: "medium-or-large" })],
      "ask",
    );
    expect(overrideOf(global, merged)).toEqual({
      level: "mine",
      added: [{ item: "program:docker", state: "ask" }],
      states: [{ item: "program:*", size: "large", state: "deny" }],
      everythingElse: "ask",
    });
    expect(overrideIsEmpty(overrideOf(global, global))).toBe(true);
  });

  it("reads and sets a state here, dropping the entry when it goes back to the level's own", () => {
    const base = { level: "mine", added: [], states: [] };
    const inherited = global.rules[0] as LevelRule;
    expect(stateHere(base, inherited)).toBe("ask");
    const denied = withStateHere(base, inherited, "deny");
    expect(denied.states).toEqual([{ item: "program:*", size: "large", state: "deny" }]);
    expect(stateHere(denied, inherited)).toBe("deny");
    expect(withStateHere(denied, inherited, "ask").states).toEqual([]);
  });
});

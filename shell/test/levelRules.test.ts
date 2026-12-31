// The approval level editor's pure part: where a new rule goes, moving and changing rows, the
// words of an item, and the words of the row that answers or hides another.

import { describe, expect, it } from "vitest";
import type { ApprovalLevel, LevelRule } from "../src/api/levelWire";
import {
  RULE_KINDS, changeRule, covers, insertionIndex, itemWords, kindWords, moveRule, ruleItem, ruleLine, withRule, withoutRule,
} from "../src/state/levelRules";
import { matchedName, neverUsedNote } from "../src/ui/settings/levelRowNames";
import { SIZED_KINDS, sizeRowShown } from "../src/state/riskSizes";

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

  it("names every kind a select lists in plain words, and its group in Risk sizes", () => {
    for (const kind of [...RULE_KINDS.map((k) => k.kind), ...SIZED_KINDS]) expect(kindWords(kind), kind).not.toBe(kind);
    expect([kindWords("program"), kindWords("tool"), kindWords("files.write", true), kindWords("capability", true)]).toEqual(["Run a program", "Call a tool", "Writing files", "Capabilities"]);
    expect(kindWords("odd.kind", true)).toBe("odd.kind");
    // Risk sizes' filter: the item, its plain words or its group's heading hold the text typed.
    expect(["bash", "RUNS", "programs", " ", "docker"].map((typed) => sizeRowShown(typed, "program:bash"))).toEqual([true, true, true, true, false]);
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

  it("says what an act on a conversation the agent started lets happen", () => {
    expect(itemWords("conversation.child:*")).toBe("Acts on any conversation the agent started");
    expect(itemWords("conversation.child:send")).toBe("Sends a message to a conversation the agent started");
    expect(itemWords("conversation.child:start")).toBe("Starts a conversation in the background");
    expect(itemWords("conversation.child:other")).toBe("Acts on a conversation the agent started (other)");
    expect(kindWords("conversation.child")).toBe("Act on a conversation it started");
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
  const LOCKED = [rule("plugin.grant:*", "ask", { size: "large" }), rule("workspace.delete:*")];

  it("names the rule above that covers it, by what it lets happen", () => {
    const l = level([rule("program:*"), rule("program:cargo", "allow")]);
    const never = [{ rule: 1, covered_by: { row: "rule" as const, index: 0 } }];
    expect(neverUsedNote(l, never, 1)).toBe("Never used: “Runs any program” above covers it first.");
    expect(neverUsedNote(l, never, 0)).toBeNull();
    const locked = [{ rule: 0, covered_by: { row: "locked" as const, index: 1 } }];
    expect(neverUsedNote(l, locked, 0, { locked: LOCKED })).toBe("Never used: the locked row “Deletes a workspace” covers it first.");
    expect(neverUsedNote(l, locked, 0)).toBe("Never used: a locked row covers it first.");
    const gone = [{ rule: 0, covered_by: { row: "rule" as const, index: 5 } }];
    expect(neverUsedNote(l, gone, 0)).toBe("Never used: rule 6 covers it first.");
  });

  it("names the Always deny item that covers it, or Always deny when the list is not known", () => {
    const l = level([rule("program:docker", "allow")]);
    const denied = [{ rule: 0, covered_by: { row: "always-deny" as const, index: 1 } }];
    expect(neverUsedNote(l, denied, 0, { alwaysDeny: ["network:*", "program:docker"] })).toBe("Never used: “Runs docker” in Always deny covers it first.");
    expect(neverUsedNote(l, denied, 0)).toBe("Never used: Always deny covers it first.");
  });
});

describe("the row that answered", () => {
  it("names an Always deny item, a rule with its number, a locked row and Everything else", () => {
    expect(matchedName({ row: "always-deny", index: 0 }, { alwaysDeny: ["program:docker"] })).toBe("“Runs docker” in Always deny");
    expect(matchedName({ row: "rule", index: 0 }, { rules: [rule("network:*")] })).toBe("“Connects anywhere” (rule 1)");
    expect(matchedName({ row: "rule", index: 2 })).toBe("rule 3");
    expect(matchedName({ row: "locked", index: 1 }, { locked: [rule("plugin.grant:*"), rule("workspace.delete:*")] })).toBe("the locked row “Deletes a workspace”");
    expect(matchedName({ row: "everything-else" })).toBe("Everything else");
  });
});

// Automated notes in the contract (packages/plugin/src/automation.ts): `ui-agent-chip` in
// COMPONENTS with the types its node and event take, the reader of its value, and the three calls a
// view makes within the person's press: what is checked before anything is sent, the message
// posted, and how the shell's `result` settles them.

import { describe, expect, expectTypeOf, it } from "vitest";
import { AGENT_CHIP_TEXT_MAX, AUTOMATION_HASH_MAX, AUTOMATION_KEY_MAX, agentChipValueOf, automationProblem, type AgentChipValue, type AutomationState } from "../src/automation";
import { COMPONENTS, type ComponentEvents, type ComponentProps } from "../src/components";
import { CallError, createView } from "../src/view/view";
import { fakePort } from "./fakePort";

const init = { t: "init", api: 1, slot: "shell.tab", context: { tab: "t", path: [], query: {} }, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular" } as const;
const HASH = "a".repeat(64);
const STATE: AutomationState = { key: "p1", approved: true, hash: HASH };

function started() {
  const { port, posted, shell } = fakePort();
  const v = createView(port);
  shell(init);
  return { v, posted, shell };
}

describe("ui-agent-chip", () => {
  it("is a component of value and label that sends change, with no children", () => {
    expect(COMPONENTS["ui-agent-chip"]).toEqual({ props: ["value", "label"], events: ["change"], children: false });
    expectTypeOf<ComponentProps["ui-agent-chip"]["value"]>().toEqualTypeOf<AgentChipValue>();
    expectTypeOf<ComponentProps["ui-agent-chip"]["label"]>().toEqualTypeOf<string>();
    expectTypeOf<ComponentEvents["ui-agent-chip"]["change"]>().toEqualTypeOf<{ value: AgentChipValue }>();
    expectTypeOf<AgentChipValue["effort"]>().toEqualTypeOf<"low" | "medium" | "high" | "max" | undefined>();
  });

  it("is built as a node with its handler", () => {
    const { v } = started();
    const seen: AgentChipValue[] = [];
    const chip = v.el("ui-agent-chip", { label: "Agent", value: { agent: "assistant", model: "balanced" } }, [], { change: (p) => { seen.push(p.value); } });
    expect(chip).toMatchObject({ tag: "ui-agent-chip", events: ["change"], props: { label: "Agent", value: { agent: "assistant", model: "balanced" } } });
  });

  it("reads a value's known fields, an absent or null option left out", () => {
    expect(agentChipValueOf({ agent: "assistant" })).toEqual({ agent: "assistant" });
    expect(agentChipValueOf({ agent: "wiki.writer", provider: "anthropic", model: "balanced", effort: "low", approvalMode: "never", extra: 1 }))
      .toEqual({ agent: "wiki.writer", provider: "anthropic", model: "balanced", effort: "low" });
    expect(agentChipValueOf({ agent: "assistant", provider: null, model: undefined, effort: null })).toEqual({ agent: "assistant" });
  });

  it("refuses anything else whole", () => {
    const bad: unknown[] = [
      null, undefined, "assistant", ["assistant"], {}, { agent: "" }, { agent: "  " }, { agent: 3 }, { agent: "a".repeat(AGENT_CHIP_TEXT_MAX + 1) },
      { agent: "assistant", provider: "" }, { agent: "assistant", provider: 7 }, { agent: "assistant", model: {} },
      { agent: "assistant", model: "m".repeat(AGENT_CHIP_TEXT_MAX + 1) }, { agent: "assistant", effort: "extreme" }, { agent: "assistant", effort: 2 },
    ];
    for (const value of bad) expect(agentChipValueOf(value)).toBeNull();
  });
});

describe("what an automation act may name", () => {
  it("takes a key, and a hash for approve and run alone", () => {
    expect(automationProblem("approve", "p1", HASH)).toBeNull();
    expect(automationProblem("run", "p1", HASH)).toBeNull();
    expect(automationProblem("revoke", "p1", undefined)).toBeNull();
    expect(automationProblem("revoke", "p1", HASH)).toContain("no hash");
    expect(automationProblem("approve", "p1", undefined)).toContain("hash");
    expect(automationProblem("run", "p1", "")).toContain("hash");
    expect(automationProblem("run", "p1", "h".repeat(AUTOMATION_HASH_MAX + 1))).toContain("hash");
    expect(automationProblem("approve", "", HASH)).toContain("key");
    expect(automationProblem("approve", 4, HASH)).toContain("key");
    expect(automationProblem("approve", "k".repeat(AUTOMATION_KEY_MAX + 1), HASH)).toContain("key");
    expect(automationProblem("stop", "p1", HASH)).toContain("act");
  });
});

describe("approveAutomation, runAutomation and revokeAutomation", () => {
  it("post one automation message each, with the key and the hash alone: never a workspace or a plugin", () => {
    const { v, posted } = started();
    void v.approveAutomation("p1", HASH);
    expect(posted.at(-1)).toEqual({ t: "automation", id: 1, act: "approve", key: "p1", hash: HASH });
    void v.runAutomation("p1", HASH);
    expect(posted.at(-1)).toEqual({ t: "automation", id: 2, act: "run", key: "p1", hash: HASH });
    void v.revokeAutomation("p1");
    expect(posted.at(-1)).toEqual({ t: "automation", id: 3, act: "revoke", key: "p1" });
  });

  it("refuse a bad key or hash before sending anything", async () => {
    const { v, posted } = started();
    const before = posted.length;
    const refused = v.approveAutomation("", HASH);
    await expect(refused).rejects.toBeInstanceOf(CallError);
    await expect(refused).rejects.toMatchObject({ code: "invalid" });
    await expect(v.runAutomation("p1", "")).rejects.toMatchObject({ code: "invalid" });
    await expect(v.revokeAutomation("k".repeat(AUTOMATION_KEY_MAX + 1))).rejects.toMatchObject({ code: "invalid" });
    expect(posted).toHaveLength(before);
  });

  it("resolve with the shell's answer: the state, whether a run started, nothing for a revoke", async () => {
    const { v, shell } = started();
    const approved = v.approveAutomation("p1", HASH);
    shell({ t: "result", id: 1, ok: true, value: { state: STATE } });
    await expect(approved).resolves.toEqual({ state: STATE });
    const ran = v.runAutomation("p1", HASH);
    shell({ t: "result", id: 2, ok: true, value: { state: STATE, started: false } });
    await expect(ran).resolves.toEqual({ state: STATE, started: false });
    const revoked = v.revokeAutomation("p1");
    shell({ t: "result", id: 3, ok: true, value: null });
    await expect(revoked).resolves.toBeUndefined();
  });

  it("reject with the shell's code: outside a press, a stale hash, the core's own number", async () => {
    const { v, shell } = started();
    const outside = v.approveAutomation("p1", HASH);
    shell({ t: "result", id: 1, ok: false, error: { code: "no-gesture", message: "Not within a press." } });
    await expect(outside).rejects.toMatchObject({ code: "no-gesture" });
    const stale = v.runAutomation("p1", HASH);
    shell({ t: "result", id: 2, ok: false, error: { code: "changed-since-shown", message: "The automation changed since it was shown." } });
    await expect(stale).rejects.toMatchObject({ code: "changed-since-shown", message: "The automation changed since it was shown." });
    const unknown = v.revokeAutomation("gone");
    shell({ t: "result", id: 3, ok: false, error: { code: -32001, message: "No automation gone." } });
    await expect(unknown).rejects.toMatchObject({ code: -32001 });
  });

  it("reject an answer that holds no state, and every call still waiting at dispose", async () => {
    const { v, shell } = started();
    const approved = v.approveAutomation("p1", HASH);
    shell({ t: "result", id: 1, ok: true, value: {} });
    await expect(approved).rejects.toMatchObject({ code: "invalid" });
    const waiting = v.runAutomation("p1", HASH);
    shell({ t: "dispose" });
    await expect(waiting).rejects.toMatchObject({ code: "disposed" });
  });
});

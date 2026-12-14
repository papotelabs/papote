// `ui-agent-chip`'s pure part (state/agentChipValue.ts): what the chip shows for a view's value,
// its absent options taken from what a new conversation of the agent would run on, and the value a
// choice in the panel makes. Reading a value as untrusted is packages/plugin's test.

import type { AgentDefaultView } from "@bindings/AgentDefaultView";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { ModelOption } from "@bindings/ModelOption";
import { describe, expect, it } from "vitest";
import { UNREAD_VALUE, agentChipValueOf, chipBase, chosenValue, shownPame, type AgentRows } from "../src/state/agentChipValue";
import type { Pame } from "../src/state/pame";

const model = (id: string, label: string): ModelOption => ({ id, label, takesEffort: true, takesImages: true });
const OPTIONS: ChoiceOptions = {
  agents: [{ name: "assistant", label: "Assistant" }],
  providers: [
    { id: "anthropic", label: "Anthropic", kind: "api", reason: null, defaultModel: "sonnet", models: [model("sonnet", "Sonnet"), model("haiku", "Haiku"), model("balanced", "Balanced")] },
    { id: "ollama", label: "Ollama", kind: "api", reason: null, defaultModel: "qwen", models: [model("qwen", "Qwen"), model("balanced", "Balanced")] },
  ],
};
const row = (name: string, provider: string, id: string, effort: AgentDefaultView["resolved"]["effort"]): AgentDefaultView => ({
  name, label: name, default: null, resolved: { provider, model: id, effort }, defaultUnavailable: false,
});
const READY: AgentRows = { status: "ready", rows: [row("assistant", "anthropic", "haiku", "high"), row("wiki.writer", "ollama", "qwen", null)] };
const BASE: Pame = { agent: "assistant", provider: "anthropic", model: "haiku", effort: "high" };

describe("what a new conversation of the agent would run on", () => {
  it("is its resolved default in the workspace", () => {
    expect(chipBase("assistant", READY, OPTIONS)).toEqual(BASE);
    expect(chipBase("wiki.writer", READY, OPTIONS)).toEqual({ agent: "wiki.writer", provider: "ollama", model: "qwen", effort: null });
  });

  it("is Papote's default for an agent the list lacks, outside a workspace, or when the list failed", () => {
    const papote = { provider: "anthropic", model: "sonnet", effort: null };
    expect(chipBase("gone.agent", READY, OPTIONS)).toEqual({ agent: "gone.agent", ...papote });
    expect(chipBase("assistant", { status: "none" }, OPTIONS)).toEqual({ agent: "assistant", ...papote });
  });

  it("is not known while the list is read, or without the options", () => {
    expect(chipBase("assistant", { status: "loading" }, OPTIONS)).toBeNull();
    expect(chipBase("assistant", { status: "none" }, null)).toBeNull();
  });
});

describe("what the chip shows", () => {
  it("shows the agent's default for every option the value leaves out", () => {
    expect(shownPame({ agent: "assistant" }, BASE, OPTIONS)).toEqual(BASE);
  });

  it("shows the value's own options over the default", () => {
    expect(shownPame({ agent: "assistant", provider: "ollama", model: "balanced", effort: "low" }, BASE, OPTIONS)).toEqual({ agent: "assistant", provider: "ollama", model: "balanced", effort: "low" });
    expect(shownPame({ agent: "assistant", effort: "max" }, BASE, OPTIONS)).toEqual({ ...BASE, effort: "max" });
    expect(shownPame({ agent: "assistant", model: "balanced" }, BASE, OPTIONS)).toEqual({ ...BASE, model: "balanced" });
  });

  it("gives a provider without a model the default's model when it offers it, else its own default", () => {
    expect(shownPame({ agent: "assistant", provider: "anthropic" }, BASE, OPTIONS)).toEqual(BASE);
    expect(shownPame({ agent: "assistant", provider: "ollama" }, BASE, OPTIONS)).toEqual({ agent: "assistant", provider: "ollama", model: "qwen", effort: "high" });
  });

  it("waits for the default only when the value needs it", () => {
    expect(shownPame({ agent: "assistant" }, null, OPTIONS)).toBeNull();
    expect(shownPame({ agent: "assistant", model: "haiku" }, null, OPTIONS)).toBeNull();
    expect(shownPame({ agent: "assistant", provider: "ollama", model: "qwen" }, null, OPTIONS)).toEqual({ agent: "assistant", provider: "ollama", model: "qwen", effort: null });
  });

  it("never carries an approval level, whatever the view sent", () => {
    const read = agentChipValueOf({ agent: "assistant", approvalMode: "never" });
    expect(read).toEqual({ agent: "assistant" });
    expect(shownPame(read ?? UNREAD_VALUE, BASE, OPTIONS)).not.toHaveProperty("approvalMode");
  });
});

describe("the value a choice makes", () => {
  it("changes the agent and leaves the untouched options to that agent's default", () => {
    expect(chosenValue({ agent: "assistant" }, BASE, { agent: "wiki.writer" }, OPTIONS)).toEqual({ agent: "wiki.writer" });
    expect(chosenValue({ agent: "assistant", provider: "anthropic", model: "haiku", effort: "low" }, { ...BASE, effort: "low" }, { agent: "wiki.writer" }, OPTIONS))
      .toEqual({ agent: "wiki.writer", provider: "anthropic", model: "haiku", effort: "low" });
  });

  it("sets the provider and the model together: the model shown when the provider offers it, else its default", () => {
    expect(chosenValue({ agent: "assistant" }, BASE, { provider: "ollama" }, OPTIONS)).toEqual({ agent: "assistant", provider: "ollama", model: "qwen" });
    expect(chosenValue({ agent: "assistant" }, { ...BASE, model: "balanced" }, { provider: "ollama" }, OPTIONS)).toEqual({ agent: "assistant", provider: "ollama", model: "balanced" });
    expect(chosenValue({ agent: "assistant" }, BASE, { model: "sonnet" }, OPTIONS)).toEqual({ agent: "assistant", provider: "anthropic", model: "sonnet" });
  });

  it("sets an effort alone, and null leaves it out again", () => {
    expect(chosenValue({ agent: "assistant" }, BASE, { effort: "max" }, OPTIONS)).toEqual({ agent: "assistant", effort: "max" });
    expect(chosenValue({ agent: "assistant", effort: "max" }, BASE, { effort: null }, OPTIONS)).toEqual({ agent: "assistant" });
  });

  it("never takes an approval level, and leaves the value given untouched", () => {
    const value = { agent: "assistant" };
    const next = chosenValue(value, BASE, { approvalMode: "never", effort: "low" }, OPTIONS);
    expect(next).toEqual({ agent: "assistant", effort: "low" });
    expect(value).toEqual({ agent: "assistant" });
  });
});

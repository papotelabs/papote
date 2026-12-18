// `ui-agent-chip`'s pure part (state/agentChipValue.ts): what the chip shows for a view's value,
// its absent options taken from what a new conversation of the agent would run on, and the value a
// choice in the panel makes. Reading a value as untrusted is packages/plugin's test.

import type { AgentDefaultView } from "@bindings/AgentDefaultView";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { ModelOption } from "@bindings/ModelOption";
import type { Tier } from "@bindings/Tier";
import type { TierRow } from "@bindings/TierRow";
import type { TiersView } from "@bindings/TiersView";
import { describe, expect, it } from "vitest";
import { UNREAD_VALUE, agentChipValueOf, chipBase, chosenValue, fileTier, shownPame, tierModel, valueTier, type AgentRows, type FileTier } from "../src/state/agentChipValue";
import type { Pame } from "../src/state/pame";

const model = (id: string, label: string): ModelOption => ({ id, label, takesEffort: true, takesImages: true, defaultEffort: null });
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

  it("is not known while the list is read, when it could not be read, or without the options", () => {
    expect(chipBase("assistant", { status: "loading" }, OPTIONS)).toBeNull();
    expect(chipBase("assistant", { status: "failed" }, OPTIONS)).toBeNull();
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

  describe("a provider without a model, for an agent whose file asks for a tier", () => {
    const tierRow = (tier: Tier, model: string | null, standsIn: Tier | null = null): TierRow => ({ tier, model, saved: null, suggested: model, standsIn });
    const view: TiersView = {
      providers: [
        { provider: "anthropic", label: "Anthropic", noneMapped: false, tiers: [tierRow("fast", "haiku"), tierRow("balanced", "sonnet"), tierRow("best", "sonnet")] },
        { provider: "ollama", label: "Ollama", noneMapped: false, tiers: [tierRow("fast", "qwen"), tierRow("balanced", null, "best"), tierRow("best", "balanced")] },
      ],
    };
    const ready: FileTier["maps"] = { status: "ready", view };

    it("reads the tier from the agent's row, when the row says it", () => {
      const rows: AgentRows = { status: "ready", rows: [{ ...row("assistant", "anthropic", "haiku", null), tier: { asked: "fast", provider: "anthropic", used: "fast" } }] };
      expect(fileTier("assistant", rows)).toBe("fast");
      // A default naming a model left no `tier` in `resolved`, but a run on another provider
      // still maps the file's: the raw tier is read.
      const exact: AgentRows = { status: "ready", rows: [{ ...row("assistant", "anthropic", "haiku", null), fileTier: "fast" }] };
      expect(fileTier("assistant", exact)).toBe("fast");
      expect(fileTier("assistant", READY)).toBeNull();
      expect(fileTier("assistant", { status: "loading" })).toBeNull();
    });

    it("shows the model the tier maps to on that provider, the stand-in tier's when unmapped, as the backend does", () => {
      expect(shownPame({ agent: "assistant", provider: "ollama" }, BASE, OPTIONS, { asked: "fast", maps: ready })).toEqual({ ...BASE, provider: "ollama", model: "qwen" });
      expect(shownPame({ agent: "assistant", provider: "ollama" }, BASE, OPTIONS, { asked: "balanced", maps: ready })).toEqual({ ...BASE, provider: "ollama", model: "balanced" });
    });

    it("keeps the default's model on the default's own provider", () => {
      expect(shownPame({ agent: "assistant", provider: "anthropic" }, BASE, OPTIONS, { asked: "best", maps: ready })).toEqual(BASE);
    });

    it("falls back as with no tier when none is mapped there, the model is not offered, or the tiers could not be read", () => {
      const unmapped: TiersView = { providers: [{ provider: "ollama", label: "Ollama", noneMapped: true, tiers: [tierRow("fast", null), tierRow("balanced", null), tierRow("best", null)] }] };
      expect(shownPame({ agent: "assistant", provider: "ollama" }, BASE, OPTIONS, { asked: "fast", maps: { status: "ready", view: unmapped } })).toEqual({ ...BASE, provider: "ollama", model: "qwen" });
      const gone: TiersView = { providers: [{ provider: "ollama", label: "Ollama", noneMapped: false, tiers: [tierRow("fast", "gone-model")] }] };
      expect(tierModel(gone, OPTIONS, "ollama", "fast")).toBeNull();
      expect(shownPame({ agent: "assistant", provider: "ollama" }, { ...BASE, model: "balanced" }, OPTIONS, { asked: "fast", maps: { status: "none" } })).toEqual({ ...BASE, provider: "ollama", model: "balanced" });
    });

    it("shows the model a tier named as the value's model maps to, on the value's provider or the default's, as a run maps it", () => {
      const none: FileTier = { asked: null, maps: ready };
      expect(valueTier("balanced")).toBe("balanced");
      expect(valueTier("qwen")).toBeNull();
      expect(shownPame({ agent: "assistant", provider: "ollama", model: "fast" }, BASE, OPTIONS, none)).toEqual({ ...BASE, provider: "ollama", model: "qwen" });
      expect(shownPame({ agent: "assistant", model: "fast" }, BASE, OPTIONS, none)).toEqual({ ...BASE, model: "haiku" });
      // The tier's own name while the mappings are read, and with none mapped there, as the value keeps it.
      const value = { agent: "assistant", provider: "ollama", model: "fast" };
      expect(shownPame(value, BASE, OPTIONS, { asked: null, maps: { status: "loading" } })).toEqual({ ...BASE, provider: "ollama", model: "fast" });
      const unmapped: TiersView = { providers: [{ provider: "ollama", label: "Ollama", noneMapped: true, tiers: [tierRow("fast", null)] }] };
      expect(shownPame(value, BASE, OPTIONS, { asked: null, maps: { status: "ready", view: unmapped } })).toEqual({ ...BASE, provider: "ollama", model: "fast" });
      expect(value.model).toBe("fast");
    });

    it("waits for the tiers while they are read, and leaves the value without a model", () => {
      const value = { agent: "assistant", provider: "ollama" };
      expect(shownPame(value, BASE, OPTIONS, { asked: "fast", maps: { status: "loading" } })).toBeNull();
      expect(value).toEqual({ agent: "assistant", provider: "ollama" });
    });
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

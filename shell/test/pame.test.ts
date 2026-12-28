import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import { describe, expect, it } from "vitest";
import {
  EFFORTS, agentLabel, agentsHere, applyPatch, chipEffort, chipTitle, defaults, diffPatch, effortNotSetLabel, fromResolved, modelDefaultEffort,
  modelLabel, modelOffered, providerDot, providerLabel, providerName, takesEffort, type Pame,
} from "../src/state/pame";

const options: ChoiceOptions = {
  agents: [{ name: "assistant", label: "Assistant" }, { name: "reviewer", label: "reviewer" }],
  providers: [
    {
      id: "anthropic", label: "Anthropic", kind: "api", reason: "ANTHROPIC_API_KEY is set", defaultModel: "claude-sonnet-5-5",
      models: [
        { id: "claude-sonnet-5-5", label: "Sonnet 5.5", takesEffort: true, takesImages: true, defaultEffort: "high" },
        { id: "shared", label: "shared", takesEffort: true, takesImages: true, defaultEffort: null },
      ],
    },
    {
      id: "demo", label: "Demo", kind: "demo", reason: null, defaultModel: "demo",
      models: [
        { id: "demo", label: "Demo", takesEffort: false, takesImages: false, defaultEffort: null },
        { id: "shared", label: "shared", takesEffort: false, takesImages: false, defaultEffort: null },
      ],
    },
  ],
};
const base: Pame = { agent: "assistant", provider: "anthropic", model: "claude-sonnet-5-5", effort: null };

describe("names", () => {
  it("names known providers and raises an unknown one's first letter", () => {
    expect(providerName("anthropic")).toBe("Anthropic");
    expect(providerName("openai")).toBe("OpenAI");
    expect(providerName("demo")).toBe("Demo");
    expect(providerName("acme")).toBe("Acme");
    expect(providerName("")).toBe("");
  });
  it("gives an unknown provider the neutral dot, never a class built from its id", () => {
    expect(providerDot("anthropic")).toBe("p-anthropic");
    expect(providerDot("x y\" onload")).toBe("p-other");
  });
  it("names providers and models by their labels, falling back to ids", () => {
    expect(providerLabel(options, "anthropic")).toBe("Anthropic");
    expect(providerLabel(null, "openai")).toBe("OpenAI");
    expect(providerLabel(options, "acme")).toBe("Acme");
    expect(modelLabel(options, "anthropic", "claude-sonnet-5-5")).toBe("Sonnet 5.5");
    expect(modelLabel(options, "anthropic", "claude-old")).toBe("claude-old");
    expect(modelLabel(null, "anthropic", "claude-sonnet-5-5")).toBe("claude-sonnet-5-5");
  });
  it("labels agents from the options, else by name", () => {
    expect(agentLabel("assistant", options.agents)).toBe("Assistant");
    expect(agentLabel("assistant", undefined)).toBe("Assistant");
    // With no option: the core's rule (engine/agent_label.rs).
    expect(agentLabel("git.engineer", options.agents)).toBe("Git engineer");
    expect(agentLabel("papote.agent-writer", undefined)).toBe("Agent writer");
    expect(agentLabel("__é..b--", undefined)).toBe("É b");
    expect(agentLabel("-._", undefined)).toBe("-._");
  });
});

describe("agentsHere", () => {
  it("lists every agent in a workspace, the Assistant alone outside", () => {
    expect(agentsHere(options.agents, false).map((a) => a.name)).toEqual(["assistant", "reviewer"]);
    expect(agentsHere(options.agents, true).map((a) => a.name)).toEqual(["assistant"]);
    expect(agentsHere([], true)).toEqual([{ name: "assistant", label: "Assistant" }]);
  });
});

describe("effort", () => {
  it("shows the effort set, and drops it for a model that takes none", () => {
    expect(chipEffort(options, { ...base, effort: "low" })).toBe("low");
    expect(chipEffort(options, { ...base, provider: "demo", model: "demo", effort: "high" })).toBeNull();
  });
  it("shows an effort not set as the level the model then runs at, as if it were set", () => {
    expect(modelDefaultEffort(options, "anthropic", "claude-sonnet-5-5")).toBe("high");
    expect(chipEffort(options, base)).toBe("high");
    expect(chipEffort(options, { ...base, model: "shared" })).toBeNull();
    expect(chipEffort(options, { ...base, provider: "demo", model: "demo" })).toBeNull();
    // While the options are not known, nothing says which level runs.
    expect(chipEffort(null, base)).toBeNull();
    expect(chipEffort(null, { ...base, effort: "medium" })).toBe("medium");
  });
  it("names what an effort picker's \"Not set\" runs at, never \"default\"", () => {
    expect(effortNotSetLabel("high")).toBe("Not set (High)");
    expect(effortNotSetLabel(null)).toBe("Not set");
  });
  it("shows an effort the chip does not offer as is", () => {
    expect(chipEffort(options, { ...base, effort: "max" })).toBe("max");
  });
  it("takes an effort while the options are unknown, so as not to hide one", () => {
    expect(takesEffort(null, base)).toBe(true);
    expect(takesEffort(options, { ...base, provider: "demo", model: "demo" })).toBe(false);
  });
  it("offers max, last", () => {
    expect(EFFORTS).toEqual(["low", "medium", "high", "max"]);
  });
  it("treats a model its provider no longer offers as not offered, with no known effort", () => {
    const gone = { ...base, model: "claude-old", effort: "high" as const };
    expect(modelOffered(options, gone)).toBe(false);
    expect(modelOffered(options, base)).toBe(true);
    expect(modelOffered(null, gone)).toBe(true);
    expect(takesEffort(options, gone)).toBe(false);
    expect(chipEffort(options, gone)).toBeNull();
    expect(takesEffort(options, { ...base, provider: "gone" })).toBe(false);
  });
  it("says it all in the title, by labels", () => {
    expect(chipTitle(options, { ...base, effort: "low" })).toBe("Assistant · Anthropic Sonnet 5.5 · Low");
    expect(chipTitle(options, { ...base, provider: "demo", model: "demo" })).toBe("Assistant · Demo Demo · no effort setting");
  });
  it("titles an effort not set by the model's level, else leaves it out", () => {
    expect(chipTitle(options, base)).toBe("Assistant · Anthropic Sonnet 5.5 · High");
    expect(chipTitle(options, { ...base, model: "shared" })).toBe("Assistant · Anthropic shared");
    expect(chipTitle(options, { ...base, model: "shared" })).not.toMatch(/default/i);
  });
});

describe("applyPatch and diffPatch", () => {
  it("takes what the backend resolved for a workspace", () => {
    expect(fromResolved("assistant", { provider: "demo", model: "demo", effort: "max" }))
      .toEqual({ agent: "assistant", provider: "demo", model: "demo", effort: "max" });
  });
  it("defaults to the Assistant on the first provider's default model", () => {
    expect(defaults(options)).toEqual(base);
    expect(defaults(null)).toBeNull();
    expect(defaults({ agents: [], providers: [] })).toBeNull();
  });
  it("keeps the model on a provider change when it is offered, else takes the default", () => {
    expect(applyPatch(options, base, { provider: "demo" }).model).toBe("demo");
    expect(applyPatch(options, { ...base, model: "shared" }, { provider: "demo" }).model).toBe("shared");
  });
  it("keeps the effort across a provider change and clears it with null", () => {
    const high = { ...base, effort: "high" as const };
    expect(applyPatch(options, high, { provider: "demo" }).effort).toBe("high");
    expect(applyPatch(options, high, { effort: null }).effort).toBeNull();
  });
  it("sends only what differs, naming the model with a new provider", () => {
    expect(diffPatch(base, base)).toBeUndefined();
    expect(diffPatch(base, { ...base, effort: "low" })).toEqual({ effort: "low" });
    expect(diffPatch(base, { ...base, provider: "demo", model: "demo" })).toEqual({ provider: "demo", model: "demo" });
    expect(diffPatch(base, { ...base, model: "shared" })).toEqual({ model: "shared" });
  });
});

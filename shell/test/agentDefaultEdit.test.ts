import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import { describe, expect, it } from "vitest";
import {
  fileEffort, generalAsDefault, generalDefaultParams, generalInheritedEffort, inheritedEffort, normalizeDefault, parseApproval, parseEffort, providerOffered, resolvedText, withApproval, withEffort, withModel, withProvider,
} from "../src/state/agentDefaultEdit";

describe("the approval default", () => {
  it("is kept beside the other fields, and alone it is a default", () => {
    expect(withApproval(null, "never")).toEqual({ approvalMode: "never" });
    expect(withApproval({ effort: "high", approvalMode: "never" }, null)).toEqual({ effort: "high" });
    expect(withApproval({ approvalMode: "never" }, null)).toBeNull();
    expect(withEffort({ approvalMode: "ask-every" }, "low")).toEqual({ effort: "low", approvalMode: "ask-every" });
    expect(withProvider(options, { approvalMode: "never" }, null)).toEqual({ approvalMode: "never" });
  });
  it("parses only the modes", () => {
    expect(parseApproval("ask-every")).toBe("ask-every");
    expect(parseApproval("")).toBeNull();
  });
});

const options: ChoiceOptions = {
  agents: [{ name: "assistant", label: "Assistant" }],
  providers: [
    {
      id: "anthropic", label: "Anthropic", kind: "api", reason: "ANTHROPIC_API_KEY is set", defaultModel: "claude-opus-5-5",
      models: [
        { id: "claude-opus-5-5", label: "Opus 5.5", takesEffort: true, takesImages: true, defaultEffort: "high" },
        { id: "shared", label: "Shared", takesEffort: true, takesImages: true, defaultEffort: null },
      ],
    },
    {
      id: "demo", label: "Demo", kind: "demo", reason: null, defaultModel: "demo",
      models: [
        { id: "demo", label: "Demo", takesEffort: false, takesImages: false, defaultEffort: null },
        { id: "shared", label: "Shared", takesEffort: false, takesImages: false, defaultEffort: null },
      ],
    },
  ],
};

describe("normalizeDefault", () => {
  it("clears an empty default, and drops a model without its provider", () => {
    expect(normalizeDefault({})).toBeNull();
    expect(normalizeDefault({ model: "demo" })).toBeNull();
    expect(normalizeDefault({ effort: "max" })).toEqual({ effort: "max" });
    expect(normalizeDefault({ provider: "demo", model: "demo" })).toEqual({ provider: "demo", model: "demo" });
  });
});

describe("withProvider, withModel, withEffort", () => {
  it("sets a provider, keeping the model only when it offers it", () => {
    expect(withProvider(options, null, "demo")).toEqual({ provider: "demo" });
    expect(withProvider(options, { provider: "anthropic", model: "shared" }, "demo")).toEqual({ provider: "demo", model: "shared" });
    expect(withProvider(options, { provider: "anthropic", model: "claude-opus-5-5", effort: "high" }, "demo"))
      .toEqual({ provider: "demo", effort: "high" });
  });
  it("unsets the provider with its model, and clears what is left empty", () => {
    expect(withProvider(options, { provider: "demo", model: "demo" }, null)).toBeNull();
    expect(withProvider(options, { provider: "demo", model: "demo", effort: "low" }, null)).toEqual({ effort: "low" });
  });
  it("sets and unsets the model and the effort", () => {
    expect(withModel({ provider: "demo" }, "demo")).toEqual({ provider: "demo", model: "demo" });
    expect(withModel({ provider: "demo", model: "demo" }, null)).toEqual({ provider: "demo" });
    expect(withEffort(null, "max")).toEqual({ effort: "max" });
    expect(withEffort({ effort: "max" }, null)).toBeNull();
  });
});

describe("the general default", () => {
  it("sends every field the default keeps, with one changed", () => {
    const current = { provider: "anthropic", model: "claude-opus-5-5", effort: "high", approvalMode: "never" } as const;
    expect(generalDefaultParams("ws", withEffort(current, "low"))).toEqual({
      workspace: "ws", provider: "anthropic", model: "claude-opus-5-5", effort: "low", approvalMode: "never",
    });
    expect(generalDefaultParams("ws", withApproval(current, null))).toEqual({
      workspace: "ws", provider: "anthropic", model: "claude-opus-5-5", effort: "high",
    });
  });
  it("sends only the workspace when cleared", () => {
    expect(generalDefaultParams("ws", null)).toEqual({ workspace: "ws" });
    expect(generalDefaultParams("ws", withApproval({ approvalMode: "never" }, null))).toEqual({ workspace: "ws" });
  });
  it("drops a model without its provider", () => {
    expect(generalDefaultParams("ws", { model: "demo" })).toEqual({ workspace: "ws" });
  });
  it("reads the view as an agent default, without its flag", () => {
    expect(generalAsDefault({ provider: "demo", approvalMode: "never", unavailable: true })).toEqual({ provider: "demo", approvalMode: "never" });
    expect(generalAsDefault({ unavailable: false })).toBeNull();
    expect(generalAsDefault(null)).toBeNull();
  });
});

describe("names", () => {
  it("parses only the offered efforts", () => {
    expect(parseEffort("max")).toBe("max");
    expect(parseEffort("")).toBeNull();
    expect(parseEffort("extreme")).toBeNull();
  });
  it("knows whether a provider is still offered", () => {
    expect(providerOffered(options, "demo")).toBe(true);
    expect(providerOffered(options, "gone")).toBe(false);
    expect(providerOffered(null, "gone")).toBe(true);
  });
  it("says what a default resolves to, by labels, without an effort where none applies", () => {
    expect(resolvedText(options, { provider: "anthropic", model: "claude-opus-5-5", effort: "max" })).toBe("Anthropic · Opus 5.5 · max");
    // An effort not set is the level the model then runs at, shown as if set; never "default".
    expect(resolvedText(options, { provider: "anthropic", model: "claude-opus-5-5", effort: null }))
      .toBe("Anthropic · Opus 5.5 · high");
    // No level known either: left out.
    expect(resolvedText(options, { provider: "anthropic", model: "shared", effort: null })).toBe("Anthropic · Shared");
    expect(resolvedText(options, { provider: "demo", model: "demo", effort: "high" })).toBe("Demo · Demo");
  });
});

describe("what an effort picker's \"Not set\" runs at", () => {
  const opus = { provider: "anthropic", model: "claude-opus-5-5", effort: null };
  it("is what the agent resolves to while its own default sets no effort", () => {
    expect(inheritedEffort(options, opus, null, null)).toBe("high");
    expect(inheritedEffort(options, { ...opus, effort: "low" }, { provider: "anthropic" }, null)).toBe("low");
  });
  it("is the file's or general default's effort once its own sets one, else the model's level", () => {
    const set = { ...opus, effort: "max" as const };
    expect(inheritedEffort(options, set, { effort: "max" }, "medium")).toBe("medium");
    expect(inheritedEffort(options, set, { effort: "max" }, null)).toBe("high");
  });
  it("leaves out the effort of an agent file whose exact model is not offered", () => {
    expect(fileEffort(options, { effort: "low" })).toBe("low");
    expect(fileEffort(options, { effort: "low", model: { kind: "exact", provider: "anthropic", model: "claude-opus-5-5" } })).toBe("low");
    expect(fileEffort(options, { effort: "low", model: { kind: "exact", provider: "anthropic", model: "gone" } })).toBeNull();
    expect(fileEffort(options, {})).toBeNull();
  });
  it("is unknown for a model that says no level or takes no effort", () => {
    expect(inheritedEffort(options, { ...opus, model: "shared" }, null, null)).toBeNull();
    expect(inheritedEffort(options, { provider: "demo", model: "demo", effort: null }, { effort: "low" }, "low")).toBeNull();
  });
  it("is, for the general default, the level of the model it names", () => {
    expect(generalInheritedEffort(options, { provider: "anthropic", model: "claude-opus-5-5" })).toBe("high");
    expect(generalInheritedEffort(options, { provider: "anthropic" })).toBeNull();
    expect(generalInheritedEffort(options, null)).toBeNull();
  });
});

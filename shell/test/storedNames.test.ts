// Cards saved before Papote wrote labels into their words hold ids: the gate card of
// papote.call_agent and the no-tier-mapped message name them by their labels when drawn, only
// where the words are that time's template (state/storedNames.ts); anything else stays as stored.

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import { describe, expect, it } from "vitest";
import { shownAction, shownFailure } from "../src/state/storedNames";

const agents = [{ name: "rust-debugger", label: "Rust debugger" }, { name: "mockups.designer", label: "Designer (Mockups)" }];
const gate = (action: string, details: string) => ({ tool: "papote.call_agent", action, details });

describe("shownAction", () => {
  it("names the agent of an old call_agent gate card by its label, in each mode", () => {
    expect(shownAction(gate("Run rust-debugger on a task", "**rust-debugger** runs inside this conversation with…"), agents)).toBe("Run Rust debugger on a task");
    expect(shownAction(gate("Hand this conversation over to mockups.designer", "**mockups.designer** becomes this conversation's agent and…"), agents))
      .toBe("Hand this conversation over to Designer (Mockups)");
    expect(shownAction(gate("Start a conversation with rust-debugger", "A new conversation with **rust-debugger** starts at once and…"), agents))
      .toBe("Start a conversation with Rust debugger");
  });

  it("keeps the id of an agent no longer offered", () => {
    expect(shownAction(gate("Run gone on a task", "**gone** runs inside this conversation"), agents)).toBe("Run gone on a task");
  });

  it("leaves a card of today's words, another tool's card and an unknown title as stored", () => {
    // Today's details name the label then the id in code: not the old opening.
    expect(shownAction(gate("Run rust-debugger on a task", "**Rust debugger** (` rust-debugger `) runs inside this conversation"), agents)).toBe("Run rust-debugger on a task");
    expect(shownAction({ tool: "files.write", action: "Run rust-debugger on a task", details: "**rust-debugger** runs inside this conversation" }, agents))
      .toBe("Run rust-debugger on a task");
    expect(shownAction(gate("Delete everything", "**rust-debugger** runs inside this conversation"), agents)).toBe("Delete everything");
  });
});

const options = { agents: [], providers: [{ id: "anthropic", label: "Anthropic API", models: [] }] } as unknown as ChoiceOptions;
const old = (agent: string, provider: string) =>
  `${agent} asks for the fast tier, and no tier is mapped on ${provider}. Map one in Settings › Providers & models, or switch model.`;

describe("shownFailure", () => {
  it("names the agent and the card's provider of an old no-tier-mapped message", () => {
    const data = { reason: "no-tier-mapped" as const, provider: "anthropic", message: old("rust-debugger", "anthropic") };
    expect(shownFailure(data, agents, options)).toBe(
      "Rust debugger asks for the fast tier, and no tier is mapped on Anthropic API. Map one in Settings › Agents & models › Model tiers, or switch model.",
    );
  });

  it("keeps the ids of what is no longer offered", () => {
    const data = { reason: "no-tier-mapped" as const, provider: "gone", message: old("ghost", "gone") };
    expect(shownFailure(data, agents, null)).toContain("ghost asks for the fast tier, and no tier is mapped on gone.");
  });

  it("leaves another provider's words, another reason and today's words as stored", () => {
    expect(shownFailure({ reason: "no-tier-mapped", provider: "openai", message: old("rust-debugger", "anthropic") }, agents, options)).toBe(old("rust-debugger", "anthropic"));
    expect(shownFailure({ reason: "other", provider: "anthropic", message: old("rust-debugger", "anthropic") }, agents, options)).toBe(old("rust-debugger", "anthropic"));
    const today = "Rust debugger asks for the fast tier, and no tier is mapped on Anthropic. Map one in Settings › Agents & models › Model tiers, or switch model.";
    expect(shownFailure({ reason: "no-tier-mapped", provider: "anthropic", message: today }, agents, options)).toBe(today);
  });
});

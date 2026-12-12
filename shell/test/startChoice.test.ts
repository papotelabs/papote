// The agent chip of a form that starts a conversation (state/startChoice.ts): it shows Papote's
// default outside any workspace and the Assistant's default in one, sends only what differs from
// it, and drops the answer of a workspace the form has left.

import { createRoot, createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";

const fake = vi.hoisted(() => ({
  pending: new Map<string, (agents: unknown[]) => void>(),
}));

vi.mock("../src/state/choices", () => ({
  choices: {
    options: {
      providers: [
        { id: "anthropic", defaultModel: "opus", models: [{ id: "opus" }, { id: "sonnet" }] },
        { id: "ollama", defaultModel: "llama", models: [{ id: "llama" }] },
      ],
    },
  },
  listAgentDefaults: (workspace: string) => new Promise((resolve) => { fake.pending.set(workspace, resolve); }),
}));

const { createStartChoice } = await import("../src/state/startChoice");

const settle = () => new Promise((r) => setTimeout(r, 0));
const assistant = (provider: string, model: string) => ({ name: "assistant", resolved: { provider, model, effort: "high" } });

describe("createStartChoice", () => {
  it("shows Papote's default outside any workspace, and sends only what was changed", async () => {
    await createRoot(async (dispose) => {
      const chip = createStartChoice(() => null);
      expect(chip.value()).toEqual({ agent: "assistant", provider: "anthropic", model: "opus", effort: null });
      expect(chip.patch()).toBeUndefined();
      await chip.choose({ model: "sonnet" });
      expect(chip.patch()).toEqual({ model: "sonnet" });
      dispose();
    });
  });

  it("shows the Assistant's default of the workspace once read, the diff against it sent", async () => {
    await createRoot(async (dispose) => {
      const chip = createStartChoice(() => "dev");
      await settle();
      expect(chip.value()).toBeNull();
      fake.pending.get("dev")?.([assistant("ollama", "llama")]);
      await settle();
      expect(chip.value()).toEqual({ agent: "assistant", provider: "ollama", model: "llama", effort: "high" });
      expect(chip.patch()).toBeUndefined();
      await chip.choose({ provider: "anthropic" });
      expect(chip.patch()).toEqual({ provider: "anthropic", model: "opus" });
      dispose();
    });
  });

  it("drops a late answer of the workspace the form has left", async () => {
    await createRoot(async (dispose) => {
      const [where, setWhere] = createSignal<string | null>("old");
      const chip = createStartChoice(where);
      await settle();
      setWhere("new");
      await settle();
      expect([...fake.pending.keys()]).toEqual(expect.arrayContaining(["old", "new"]));
      fake.pending.get("old")?.([assistant("ollama", "llama")]);
      await settle();
      expect(chip.value()).toBeNull();
      fake.pending.get("new")?.([]);
      await settle();
      // No Assistant row: Papote's default.
      expect(chip.value()).toEqual({ agent: "assistant", provider: "anthropic", model: "opus", effort: null });
      dispose();
    });
  });
});

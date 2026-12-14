// The new-conversation form's Own working folder switch (state/startChoice.ts
// createOwnFolderChoice): offered only when an added plugin fills conversation.workingFolder, set
// from the workspace's setting, changed for this conversation, forgotten when the form moves to
// another workspace.

import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";
import { createRoot, createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";

vi.mock("../src/state/choices", () => ({ choices: { options: undefined }, listAgentDefaults: () => new Promise(() => undefined) }));

const { createOwnFolderChoice, fillsWorkingFolder } = await import("../src/state/startChoice");

/** A snapshot whose plugins each fill the slot or not; only the field read matters here. */
function snapshot(fills: Record<string, boolean>): PluginsSnapshot {
  const plugins = Object.fromEntries(
    Object.entries(fills).map(([id, f]) => [id, { id, workingFolder: f ? [{ handler: "worktree" }] : [] }]),
  );
  return { plugins } as unknown as PluginsSnapshot;
}
const settings = (on: boolean) => ({ ownWorkingFolderByDefault: on }) as WorkspaceSettings;
const settle = () => new Promise((r) => setTimeout(r, 0));

describe("fillsWorkingFolder", () => {
  it("is true only when a plugin lists a working-folder entry", () => {
    expect(fillsWorkingFolder(undefined)).toBe(false);
    expect(fillsWorkingFolder(snapshot({ files: false }))).toBe(false);
    expect(fillsWorkingFolder(snapshot({ files: false, git: true }))).toBe(true);
    expect(fillsWorkingFolder({ plugins: { gone: null } })).toBe(false);
  });
});

describe("createOwnFolderChoice", () => {
  it("is not offered, and sends nothing, without a filler or outside a workspace", () => {
    createRoot((dispose) => {
      const none = createOwnFolderChoice(() => "dev", () => snapshot({ files: false }), () => settings(true));
      expect(none.offered()).toBe(false);
      expect(none.value()).toBeUndefined();
      const home = createOwnFolderChoice(() => null, () => snapshot({ git: true }), () => settings(true));
      expect(home.offered()).toBe(false);
      expect(home.value()).toBeUndefined();
      dispose();
    });
  });

  it("starts from the workspace's setting and sends the person's change", () => {
    createRoot((dispose) => {
      const [byDefault, setByDefault] = createSignal<WorkspaceSettings | undefined>(undefined);
      const choice = createOwnFolderChoice(() => "dev", () => snapshot({ git: true }), byDefault);
      expect(choice.offered()).toBe(true);
      // The setting not known yet: the core applies it.
      expect(choice.byDefault()).toBeNull();
      expect(choice.on()).toBe(false);
      expect(choice.value()).toBeUndefined();
      setByDefault(settings(true));
      expect(choice.on()).toBe(true);
      expect(choice.value()).toBe(true);
      choice.set(false);
      expect(choice.on()).toBe(false);
      expect(choice.value()).toBe(false);
      dispose();
    });
  });

  it("forgets the person's choice when the form moves to another workspace", async () => {
    await createRoot(async (dispose) => {
      const [where, setWhere] = createSignal<string | null>("dev");
      const choice = createOwnFolderChoice(where, () => snapshot({ git: true }), () => settings(false));
      choice.set(true);
      expect(choice.value()).toBe(true);
      setWhere("other");
      await settle();
      expect(choice.on()).toBe(false);
      expect(choice.value()).toBe(false);
      dispose();
    });
  });
});

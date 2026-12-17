// A list of conversations from several workspaces names each row's approval level in its own
// workspace (state/levels.ts: loadLevelNames, levelNameIn).

import { describe, expect, it, vi } from "vitest";

const fake = vi.hoisted(() => ({ asked: [] as unknown[] }));

vi.mock("../src/state/client", () => ({
  connection: {
    request: (_method: string, params: { scope: "template" | { workspace: string } }) => {
      fake.asked.push(params.scope);
      const name = params.scope === "template" ? "Template checks" : "Team checks";
      return Promise.resolve({ levels: [{ id: "important-only", name, description: "" }] });
    },
    onReady: () => () => undefined,
  },
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));

import { levelNameIn, loadLevelNames } from "../src/state/levels";

describe("level names by workspace", () => {
  it("resolves each row against its own workspace, reading each once", async () => {
    expect(levelNameIn("team", "important-only")).not.toBe("Team checks");
    await Promise.all([loadLevelNames("team"), loadLevelNames("team"), loadLevelNames(null)]);
    expect(levelNameIn("team", "important-only")).toBe("Team checks");
    expect(levelNameIn(null, "important-only")).toBe("Template checks");
    expect(levelNameIn("other", "important-only")).not.toBe("Team checks");
    expect(fake.asked).toHaveLength(2);
    expect(levelNameIn("team", "toString")).toBe("toString");
  });
});

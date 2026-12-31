// `plugin.ungranted` and `plugin.dismissNew` as the shell sends them (state/pluginNewAsks.ts).

import { describe, expect, it, vi } from "vitest";

const fake = vi.hoisted(() => ({ calls: [] as { method: string; params: unknown }[] }));

vi.mock("../src/state/client", () => ({
  connection: {
    request: (method: string, params: unknown) => {
      fake.calls.push({ method, params });
      return Promise.resolve(method === "plugin.ungranted" ? { plugins: [{ plugin: "browser", version: "2.0.0", ungranted: [], heldBack: [] }] } : {});
    },
  },
}));

const { dismissNewPermissions, readUngranted } = await import("../src/state/pluginNewAsks");

const perms = { files: { read: [], write: [], cache: [] }, programs: { always: [], detect: [] }, network: ["page.example"], embed: [], secrets: [], host: [] };

describe("new asks on the wire", () => {
  it("reads every workspace's, and answers the plugins listed", async () => {
    await expect(readUngranted()).resolves.toEqual([{ plugin: "browser", version: "2.0.0", ungranted: [], heldBack: [] }]);
    expect(fake.calls.at(-1)).toEqual({ method: "plugin.ungranted", params: {} });
  });

  it("dismisses exactly what was shown, in its workspace", async () => {
    await dismissNewPermissions("papote", "browser", perms);
    expect(fake.calls.at(-1)).toEqual({ method: "plugin.dismissNew", params: { workspace: "papote", plugin: "browser", permissions: perms } });
  });
});

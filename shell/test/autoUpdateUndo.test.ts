// The Undo of a self-applied update (bell entry and toast of kind `plugin-updated`): it calls
// `plugin.undoInstall { plugin }` and answers with the manual Undo's toasts (state/installFlow.ts).

import { beforeEach, describe, expect, it, vi } from "vitest";

const fake = vi.hoisted(() => ({
  calls: [] as { method: string; params: unknown }[],
  fail: null as Error | null,
  pushed: [] as { text: string; tone: string }[],
}));

vi.mock("../src/state/client", () => ({
  connection: {
    onPluginInstalledChanged: () => () => {},
    onPluginReloaded: () => () => {},
    onReady: () => () => {},
    request: (method: string, params: unknown) => {
      fake.calls.push({ method, params });
      return fake.fail
        ? Promise.reject(fake.fail)
        : Promise.resolve({ plugin: "files", version: "1.2.0", kind: "undone", ungranted: [], warnings: [] });
    },
  },
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
  workspaces: { list: [] },
}));
vi.mock("../src/state/toasts", () => ({
  toasts: { pushView: (_o: unknown, _id: string, _t: string, view: { text: string; tone: string }) => { fake.pushed.push(view); } },
}));

const { undoLast } = await import("../src/state/installFlow");

beforeEach(() => {
  fake.calls.length = 0;
  fake.pushed.length = 0;
  fake.fail = null;
});

describe("Undo of an automatic update", () => {
  it("calls plugin.undoInstall for the plugin and says it succeeded", async () => {
    await undoLast("files", "Files");
    expect(fake.calls).toEqual([{ method: "plugin.undoInstall", params: { plugin: "files" } }]);
    expect(fake.pushed).toHaveLength(1);
    expect(fake.pushed[0]?.tone).toBe("success");
  });

  it("says why when the server refuses", async () => {
    fake.fail = new Error("a newer version is kept");
    await undoLast("files", "Files");
    expect(fake.pushed).toHaveLength(1);
    expect(fake.pushed[0]?.tone).toBe("danger");
    expect(fake.pushed[0]?.text).toContain("a newer version is kept");
  });
});

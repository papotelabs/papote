// The shell's one OpenViews on the connection (state/viewsOpen.ts): a mounted view tells the
// server once, its last close says so, and each `hello` tells again the views still open.

import { beforeEach, describe, expect, it, vi } from "vitest";

const fake = vi.hoisted(() => ({
  calls: [] as { method: string; params: unknown }[],
  ready: true,
  onReady: [] as (() => void)[],
}));

vi.mock("../src/state/client", () => ({
  connection: {
    request: (method: string, params: unknown) => {
      fake.calls.push({ method, params });
      return Promise.resolve(null);
    },
    isReady: () => fake.ready,
    onReady: (handler: () => void) => {
      fake.onReady.push(handler);
      return () => undefined;
    },
  },
}));

const { viewOpened, viewsTold } = await import("../src/state/viewsOpen");

beforeEach(() => {
  fake.calls.length = 0;
  fake.ready = true;
});

describe("viewsOpen", () => {
  it("tells the first open and the last close of a plugin's views", async () => {
    const closeA = viewOpened("dev", "files");
    const closeB = viewOpened("dev", "files");
    await viewsTold("dev", "files");
    expect(fake.calls).toEqual([{ method: "plugin.viewOpened", params: { workspace: "dev", plugin: "files" } }]);
    closeA();
    closeA();
    expect(fake.calls).toHaveLength(1);
    closeB();
    expect(fake.calls.at(-1)).toEqual({ method: "plugin.viewClosed", params: { workspace: "dev", plugin: "files" } });
  });

  it("tells again, on each hello, the views still open, including one opened while down", () => {
    fake.ready = false;
    const close = viewOpened("dev", "git");
    expect(fake.calls).toEqual([]);
    fake.ready = true;
    for (const handler of fake.onReady) handler();
    expect(fake.calls).toEqual([{ method: "plugin.viewOpened", params: { workspace: "dev", plugin: "git" } }]);
    close();
  });
});

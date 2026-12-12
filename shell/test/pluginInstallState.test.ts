// The install plan kept while the install view shows it (state/pluginInstall.ts): a newer pick
// wins over an older plan's late answer, a refusal keeps the server's reason, an expired or
// forgotten plan stops a late answer, and an installed plugin's change reads its topics again.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";

interface Call { method: string; params: unknown; resolve: (v: unknown) => void; reject: (e: unknown) => void }

const h = vi.hoisted(() => ({
  calls: [] as Call[],
  refreshed: [] as string[],
  changed: [] as ((e: { plugin: string }) => void)[],
}));

vi.mock("../src/state/client", () => ({
  connection: {
    request: (method: string, params: unknown) => new Promise((resolve, reject) => { h.calls.push({ method, params, resolve, reject }); }),
    onPluginInstalledChanged: (fn: (e: { plugin: string }) => void) => { h.changed.push(fn); return () => undefined; },
    onReady: () => () => undefined,
  },
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
  topics: {
    refresh: (matches: (topic: string) => boolean) => {
      for (const t of ["workspace/dev/plugins", "workspace/dev", "conversations"]) if (matches(t)) h.refreshed.push(t);
    },
  },
}));

const { expireInstall, forgetInstall, installState, prepareInstall } = await import("../src/state/pluginInstall");
const { installsOf } = await import("../src/state/reloadCount");

const flush = () => new Promise((r) => setTimeout(r, 0));
const plan = (name: string) => ({ planId: `plan-${name}` }) as unknown;
const picked = "folder" as unknown as Parameters<typeof prepareInstall>[1];

beforeEach(() => {
  h.calls.length = 0;
  h.refreshed.length = 0;
  forgetInstall();
});

describe("pluginInstall", () => {
  it("keeps the newest pick's plan when an older one answers late", async () => {
    void prepareInstall("C:/a", picked);
    void prepareInstall("C:/b", picked);
    expect(installState()).toMatchObject({ status: "planning", path: "C:/b" });
    h.calls[1]?.resolve(plan("b"));
    await flush();
    h.calls[0]?.resolve(plan("a"));
    await flush();
    expect(installState()).toMatchObject({ status: "ready", path: "C:/b", result: { planId: "plan-b" } });
    expect(h.calls[0]?.params).toEqual({ path: "C:/a", mode: "copy" });
  });

  it("says why a plan was refused, and drops a late answer once expired or forgotten", async () => {
    void prepareInstall("C:/bad", picked);
    h.calls[0]?.reject(new RpcFailure({ code: codes.invalidParams, message: "no plugin.json" }));
    await flush();
    expect(installState()).toMatchObject({ status: "refused", path: "C:/bad", message: "no plugin.json" });

    void prepareInstall("C:/slow", picked);
    expireInstall();
    h.calls[1]?.resolve(plan("slow"));
    await flush();
    expect(installState()).toMatchObject({ status: "refused", refusal: { reason: "plan-expired" } });

    void prepareInstall("C:/left", picked);
    forgetInstall();
    h.calls[2]?.resolve(plan("left"));
    await flush();
    expect(installState()).toEqual({ status: "idle" });
  });

  it("reads every plugins topic again when an installed plugin changes", () => {
    const before = installsOf("dice");
    for (const fn of h.changed) fn({ plugin: "dice" });
    expect(h.refreshed).toEqual(["workspace/dev/plugins"]);
    expect(installsOf("dice")).toBe(before + 1);
  });
});

import type { PluginPermissions } from "@bindings/PluginPermissions";
import type { PluginReloadResult } from "@bindings/PluginReloadResult";
import { createEffect, createRoot } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { Connection } from "../src/api/connection";
import { RpcFailure, codes } from "../src/api/rpc";
import { parseIncoming } from "../src/api/incomingWire";
import {
  grantFailureOf,
  grantKey,
  newGrantsOf,
  reloadEach,
  reloadErrorText,
  reloadSummary,
  replaceGrants,
  type ReloadOutcome,
} from "../src/state/pluginReload";
import { bumpReload, reloadsOf } from "../src/state/reloadCount";
import { FakeSocket, settle } from "./fakes";

const NAMES: Record<string, string> = { demo: "Demo", git: "Git", wiki: "Wiki", "folder:broken": "broken" };
const nameOf = (key: string) => NAMES[key] ?? key;
const fail = (code: number, message = "server words", data?: unknown) => new RpcFailure({ code, message, data });

const NONE: PluginPermissions = { files: { read: [], write: [], cache: [] }, programs: { always: [], detect: [] }, network: [], embed: [], secrets: [], host: [] };
const net = (...hosts: string[]): PluginPermissions => ({ ...NONE, network: hosts });
const result = (plugin: string, ungranted: { workspace: string; permissions: PluginPermissions }[] = [], version = "1.0.1"): PluginReloadResult => ({ plugin, version, ungranted });

describe("reloadEach", () => {
  it("reloads each key in order, one at a time, and goes on past a refusal", async () => {
    const order: string[] = [];
    let running = 0;
    const reload = async (key: string) => {
      running += 1;
      expect(running).toBe(1);
      order.push(key);
      await Promise.resolve();
      running -= 1;
      if (key === "folder:broken") throw fail(codes.invalidParams, "plugin.json: expected a string at line 3");
      return result(key);
    };
    const outcomes = await reloadEach(["demo", "folder:broken", "git"], reload, nameOf);
    expect(order).toEqual(["demo", "folder:broken", "git"]);
    expect(outcomes.map((o) => o.ok)).toEqual([true, false, true]);
    expect(outcomes[1]).toEqual({ key: "folder:broken", ok: false, error: "broken: plugin.json: expected a string at line 3" });
  });

  it("says nothing was reloaded for an empty source", async () => {
    expect(reloadSummary(await reloadEach([], () => Promise.reject(new Error("never")), nameOf), nameOf)).toBe("No plugin to reload.");
  });
});

describe("reloadErrorText", () => {
  it("words each refusal of plugin.reload", () => {
    expect(reloadErrorText(fail(codes.invalidParams, "it names another id: restart Papote to read it under its new id"), "Demo"))
      .toBe("Demo: it names another id: restart Papote to read it under its new id");
    expect(reloadErrorText(fail(codes.notFound), "Demo")).toMatch(/no longer among the plugins Papote found/);
    expect(reloadErrorText(fail(codes.disconnected), "Demo")).toMatch(/Not connected/);
    expect(reloadErrorText(fail(codes.invalidParams, ""), "Demo")).toBe("Demo could not be reloaded.");
    expect(reloadErrorText(new Error("boom"), "Demo")).toBe("Demo could not be reloaded.");
  });
});

describe("reloadSummary", () => {
  const ok = (key: string): ReloadOutcome => ({ key, ok: true, result: result(key) });
  const no = (key: string): ReloadOutcome => ({ key, ok: false, error: "x" });
  it("counts the plugins reloaded, with the plural the locale picks, and names those kept", () => {
    expect(reloadSummary([ok("demo")], nameOf)).toBe("1 plugin reloaded.");
    expect(reloadSummary([ok("demo"), ok("git")], nameOf)).toBe("2 plugins reloaded.");
    expect(reloadSummary([ok("demo"), no("git"), no("wiki")], nameOf)).toBe("1 plugin reloaded. Kept as before: Git and Wiki.");
    expect(reloadSummary([no("git")], nameOf)).toBe("0 plugins reloaded. Kept as before: Git.");
  });
});

describe("new grants", () => {
  it("lists what is new per plugin and workspace, in the order answered, skipping refusals", () => {
    const outcomes: ReloadOutcome[] = [
      { key: "demo", ok: true, result: result("demo", [{ workspace: "dev", permissions: net("api.example.com") }, { workspace: "home", permissions: net("api.example.com") }]) },
      { key: "git", ok: false, error: "no" },
      { key: "wiki", ok: true, result: result("wiki") },
      { key: "folder:weather", ok: true, result: result("weather", [{ workspace: "dev", permissions: net("wttr.in") }], "0.2.0") },
    ];
    const grants = newGrantsOf(outcomes);
    expect(grants.map(grantKey)).toEqual(["demo\ndev", "demo\nhome", "weather\ndev"]);
    // A folder refused before is named by its id once its manifest reads.
    expect(grants[2]).toEqual({ plugin: "weather", version: "0.2.0", workspace: "dev", permissions: net("wttr.in") });
  });

  it("puts a plugin reloaded again in place of its old entries, keeping the others", () => {
    const grants = newGrantsOf([
      { key: "git", ok: true, result: result("git", [{ workspace: "dev", permissions: net("github.com") }]) },
      { key: "demo", ok: true, result: result("demo", [{ workspace: "dev", permissions: net("a") }, { workspace: "home", permissions: net("a") }]) },
      { key: "wiki", ok: true, result: result("wiki", [{ workspace: "dev", permissions: net("w") }]) },
    ]);
    const again = replaceGrants(grants, result("demo", [{ workspace: "home", permissions: net("a", "b") }], "1.0.2"));
    expect(again.map(grantKey)).toEqual(["git\ndev", "demo\nhome", "wiki\ndev"]);
    expect(again[1]?.permissions).toEqual(net("a", "b"));
    expect(again[1]?.version).toBe("1.0.2");
    // Nothing new any more: its entries go.
    expect(replaceGrants(grants, result("demo")).map(grantKey)).toEqual(["git\ndev", "wiki\ndev"]);
    // A plugin not listed yet goes last.
    expect(replaceGrants([], result("demo", [{ workspace: "dev", permissions: net("a") }])).map(grantKey)).toEqual(["demo\ndev"]);
  });
});

describe("grantFailureOf", () => {
  it("offers to reload again on -32002, says -32003 and the rest", () => {
    expect(grantFailureOf(fail(codes.conflict, "changed", { reason: "changed", plugin: { id: "demo", name: "Demo" } }), "Demo", "Dev").kind).toBe("changed");
    expect(grantFailureOf(fail(codes.conflict, "changed"), "Demo", "Dev")).toEqual({
      kind: "changed",
      text: "Demo changed since this was shown, so nothing was granted. Reload it to see what it asks for now.",
    });
    expect(grantFailureOf(fail(codes.busy), "Demo", "Dev")).toEqual({ kind: "busy", text: "Another change to Dev's plugins is under way. Try again in a moment." });
    expect(grantFailureOf(fail(codes.notFound), "Demo", "Dev").text).toBe("Demo is no longer added to Dev.");
    expect(grantFailureOf(fail(codes.disconnected), "Demo", "Dev").text).toMatch(/Not connected/);
    expect(grantFailureOf(new Error("boom"), "Demo", "Dev")).toEqual({ kind: "other", text: "Demo could not be granted this: boom" });
  });
});

describe("plugin.reloaded on the wire", () => {
  it("is read with its plugin, and refused without one", () => {
    expect(parseIncoming(JSON.stringify({ jsonrpc: "2.0", method: "plugin.reloaded", params: { plugin: "demo" } })))
      .toEqual({ kind: "plugin-reloaded", reloaded: { plugin: "demo" } });
    for (const params of [{}, { plugin: "" }, { plugin: 3 }, null, "demo"]) {
      expect(parseIncoming(JSON.stringify({ jsonrpc: "2.0", method: "plugin.reloaded", params }))).toBeNull();
    }
  });

  it("reaches the connection's handlers, and none once unlistened", async () => {
    const sockets: FakeSocket[] = [];
    const connection = new Connection({
      getLaunch: () => Promise.resolve({ url: "ws://127.0.0.1:4100", token: "ab".repeat(32) }),
      reportError: () => undefined,
      openSocket: (url, protocols) => {
        const s = new FakeSocket(url, protocols);
        sockets.push(s);
        return s;
      },
      setTimer: () => undefined,
      clearTimer: () => undefined,
    });
    const onReloaded = vi.fn();
    const onEvent = vi.fn();
    connection.onPluginEvent(onEvent);
    const off = connection.onPluginReloaded(onReloaded);
    connection.start();
    await settle();
    const socket = sockets[0];
    if (!socket) throw new Error("no socket");
    socket.open();
    await settle();
    socket.reply(socket.lastRequest().id, { api: 1, server: "0.1.0" });
    await settle();
    socket.notify({ plugin: "demo" }, "plugin.reloaded");
    socket.notify({}, "plugin.reloaded");
    expect(onReloaded.mock.calls).toEqual([[{ plugin: "demo" }]]);
    expect(onEvent).not.toHaveBeenCalled();
    off();
    socket.notify({ plugin: "demo" }, "plugin.reloaded");
    expect(onReloaded).toHaveBeenCalledTimes(1);
    connection.stop();
  });
});

describe("reloadsOf", () => {
  it("changes for the plugin reloaded only, and what tracks it runs again", () => {
    const seen: number[] = [];
    const seenOther: number[] = [];
    const dispose = createRoot((d) => {
      createEffect(() => { seen.push(reloadsOf("rl-demo")); });
      createEffect(() => { seenOther.push(reloadsOf("rl-git")); });
      return d;
    });
    bumpReload("rl-demo");
    bumpReload("rl-demo");
    expect(reloadsOf("rl-demo")).toBe(2);
    expect(seen).toEqual([0, 1, 2]);
    expect(seenOther).toEqual([0]);
    dispose();
  });
});

import { describe, expect, it } from "vitest";
import { HostCalls, type HostPorts } from "../src/plugins/hostCalls";
import { BADGE_CHANGED, isBadgeChanged } from "../src/plugins/badgeChanged";

function ports() {
  const sent: { method: string; params: Record<string, unknown> }[] = [];
  const ports: HostPorts = {
    watch: (params) => { sent.push({ method: "fs.watch", params: { ...params } }); return Promise.resolve({}); },
    unwatch: (params) => { sent.push({ method: "fs.unwatch", params: { ...params } }); return Promise.resolve({}); },
    reveal: (params) => { sent.push({ method: "plugin.reveal", params: { ...params } }); return Promise.resolve({ opened: "/data" }); },
  };
  return { sent, ports };
}

describe("host calls", () => {
  it("only a papote: handler is a host call", () => {
    expect(HostCalls.handles("papote:watch")).toBe(true);
    expect(HostCalls.handles("editor.version")).toBe(false);
  });

  it("watch keeps one view's ids apart from another's and answers the full id", async () => {
    const a = ports();
    const b = ports();
    const one = new HostCalls(a.ports, "dev", "files");
    const two = new HostCalls(b.ports, "dev", "files");
    const first = await one.call("papote:watch", { id: "x", paths: ["a.txt"] });
    const second = await two.call("papote:watch", { id: "x", paths: ["a.txt"] });
    expect(first).not.toEqual(second);
    expect(a.sent[0]).toEqual({ method: "fs.watch", params: { workspace: "dev", plugin: "files", id: (first as { id: string }).id, paths: ["a.txt"] } });
  });

  it("refuses a bad id or paths before asking the server", async () => {
    const p = ports();
    const calls = new HostCalls(p.ports, "dev", "files");
    await expect(calls.call("papote:watch", { id: "has space", paths: [] })).rejects.toThrow("id");
    await expect(calls.call("papote:watch", { id: "ok", paths: [1] })).rejects.toThrow("paths");
    await expect(calls.call("papote:reveal", {})).rejects.toThrow("path");
    await expect(calls.call("papote:nothing", {})).rejects.toThrow("unknown");
    expect(p.sent).toEqual([]);
  });

  it("unwatch and the view's end stop the server's watches", async () => {
    const p = ports();
    const calls = new HostCalls(p.ports, "dev", "files");
    const { id } = (await calls.call("papote:watch", { id: "a", paths: ["x"] })) as { id: string };
    await calls.call("papote:watch", { id: "b", paths: ["y"] });
    await calls.call("papote:unwatch", { id: "a" });
    calls.end();
    const stops = p.sent.filter((s) => s.method === "fs.unwatch").map((s) => s.params.id);
    expect(stops[0]).toBe(id);
    expect(stops).toHaveLength(2);
  });

  it("reveal sends the path to the plugin.reveal method", async () => {
    const p = ports();
    const answer = await new HostCalls(p.ports, "dev", "monitor").call("papote:reveal", { path: "/data/x" });
    expect(answer).toEqual({ opened: "/data" });
    expect(p.sent).toEqual([{ method: "plugin.reveal", params: { workspace: "dev", plugin: "monitor", path: "/data/x" } }]);
  });
});

describe("badge.changed", () => {
  const event = (data: unknown, name = BADGE_CHANGED, plugin = "git") => ({ workspace: "dev", plugin, name, data });

  it("is for the plugin's own panes in its workspace", () => {
    expect(isBadgeChanged(event(null), "dev", "git", "changes")).toBe(true);
    expect(isBadgeChanged(event(null, BADGE_CHANGED, "other"), "dev", "git", "changes")).toBe(false);
    expect(isBadgeChanged(event(null), "elsewhere", "git", "changes")).toBe(false);
    expect(isBadgeChanged(event(null, "look"), "dev", "git", "changes")).toBe(false);
  });

  it("names one pane or all of them", () => {
    expect(isBadgeChanged(event({ pane: "changes" }), "dev", "git", "changes")).toBe(true);
    expect(isBadgeChanged(event({ pane: "branches" }), "dev", "git", "changes")).toBe(false);
    expect(isBadgeChanged(event({}), "dev", "git", "changes")).toBe(true);
  });
});

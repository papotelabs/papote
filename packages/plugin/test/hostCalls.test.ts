import { describe, expect, it } from "vitest";
import { createHost, type HostLink } from "../src/view/host.js";

/** A link that records calls and lets the test fire view events. */
function link(answers: Record<string, unknown> = {}) {
  const calls: { handler: string; args: Record<string, unknown> }[] = [];
  const listeners = new Map<string, ((data: unknown) => unknown)[]>();
  const made: HostLink = {
    call: (handler, args) => {
      calls.push({ handler, args });
      const answer = answers[handler];
      return answer instanceof Error ? Promise.reject(answer) : Promise.resolve(answer);
    },
    onEvent: (name, fn) => { listeners.set(name, [...(listeners.get(name) ?? []), fn]); },
  };
  const fire = (name: string, data: unknown): void => { for (const fn of listeners.get(name) ?? []) fn(data); };
  return { made, calls, fire, listeners };
}

describe("watching paths", () => {
  it("asks the shell and tells the change of its own watch only", async () => {
    const l = link({ "papote:watch": { id: "v1.files" } });
    const host = createHost(l.made);
    const seen: string[][] = [];
    await host.watch("files", ["a.txt", "src/"], (paths) => { seen.push(paths); });
    expect(l.calls).toEqual([{ handler: "papote:watch", args: { id: "files", paths: ["a.txt", "src/"] } }]);
    l.fire("fs.changed", { id: "v1.other", paths: ["x"] });
    l.fire("fs.changed", { id: "v1.files", paths: ["a.txt"] });
    l.fire("fs.changed", { id: "v1.files", paths: "bad" });
    l.fire("fs.changed", null);
    expect(seen).toEqual([["a.txt"]]);
  });

  it("listens once however many watches there are", async () => {
    const l = link({ "papote:watch": { id: "v1.a" } });
    const host = createHost(l.made);
    await host.watch("a", ["x"], () => undefined);
    await host.watch("b", ["y"], () => undefined);
    expect(l.listeners.get("fs.changed")).toHaveLength(1);
  });

  it("stops: no more changes, and the shell is told once", async () => {
    const l = link({ "papote:watch": { id: "v1.a" }, "papote:unwatch": {} });
    const host = createHost(l.made);
    const seen: string[][] = [];
    const watch = await host.watch("a", ["x"], (paths) => { seen.push(paths); });
    await watch.stop();
    await watch.stop();
    l.fire("fs.changed", { id: "v1.a", paths: ["x"] });
    expect(seen).toEqual([]);
    expect(l.calls.filter((c) => c.handler === "papote:unwatch")).toEqual([{ handler: "papote:unwatch", args: { id: "a" } }]);
  });

  it("rejects when the shell refuses, and when it answers no id", async () => {
    const refused = createHost(link({ "papote:watch": new Error("outside the plugin's granted folders") }).made);
    await expect(refused.watch("a", ["/etc"], () => undefined)).rejects.toThrow("outside");
    const odd = createHost(link({ "papote:watch": {} }).made);
    await expect(odd.watch("a", ["x"], () => undefined)).rejects.toThrow("no id");
  });
});

describe("revealing a folder", () => {
  it("asks the shell with the path", async () => {
    const l = link({ "papote:reveal": { opened: "/data" } });
    await createHost(l.made).reveal("/data/x");
    expect(l.calls).toEqual([{ handler: "papote:reveal", args: { path: "/data/x" } }]);
  });

  it("rejects with the reason", async () => {
    const host = createHost(link({ "papote:reveal": new Error("the plugin does not hold the `reveal` permission") }).made);
    await expect(host.reveal("/data")).rejects.toThrow("reveal");
  });
});

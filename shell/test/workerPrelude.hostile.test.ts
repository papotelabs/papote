// The prelude's lists against the TypeScript copies (they must not drift), and the host calls a
// hostile view can make once the server is remote. workerPrelude.test.ts has the plain cases.

import { describe, expect, it, vi } from "vitest";
import PRELUDE from "../public/view-prelude.js?raw";
import { HostCalls, type HostPorts } from "../src/plugins/hostCalls";
import { REMOVED_GLOBALS, REMOVED_NAVIGATOR, REMOVED_PATTERN, REMOVED_STORAGE } from "../src/plugins/workerPrelude";

/** The string list `var <name> = [ ... ];` of the prelude's text. */
function listIn(name: string): string[] {
  const open = `var ${name} = [`;
  const from = PRELUDE.indexOf(open);
  const to = from < 0 ? -1 : PRELUDE.indexOf("]", from + open.length);
  if (to < 0 || to === from + open.length) throw new Error(`no list ${name} in the prelude`);
  return [...PRELUDE.slice(from + open.length, to).matchAll(/"([^"]+)"/g)].map((m) => m[1] ?? "");
}

function run(scope: Record<string, unknown>): void {
  // eslint-disable-next-line @typescript-eslint/no-implied-eval, @typescript-eslint/no-unsafe-call -- the prelude's own text, against a fake global
  new Function("globalThis", PRELUDE)(scope);
}

describe("the prelude and its TypeScript copy", () => {
  it("list the same globals, navigator members and storage, in the same words", () => {
    expect(listIn("REMOVED_GLOBALS")).toEqual([...REMOVED_GLOBALS]);
    expect(listIn("REMOVED_NAVIGATOR")).toEqual([...REMOVED_NAVIGATOR]);
    expect(listIn("REMOVED_STORAGE")).toEqual([...REMOVED_STORAGE]);
  });

  it("match the same pattern", () => {
    const text = /var REMOVED_PATTERN = \/(.+)\/(\w*);/.exec(PRELUDE);
    expect(text).not.toBeNull();
    expect(new RegExp(text?.[1] ?? "", text?.[2] ?? "").source).toBe(REMOVED_PATTERN.source);
    expect(new RegExp(text?.[1] ?? "", text?.[2] ?? "").flags).toBe(REMOVED_PATTERN.flags);
  });

  it("name the way out of a session and of a server: every network and storage API a worker has, and the web storage", () => {
    for (const name of ["fetch", "XMLHttpRequest", "WebSocket", "EventSource", "WebTransport", "importScripts", "Worker", "SharedWorker", "indexedDB", "caches", "BroadcastChannel", "cookieStore"]) {
      expect(REMOVED_GLOBALS, name).toContain(name);
    }
    expect(REMOVED_STORAGE).toEqual(["sessionStorage", "localStorage"]);
    expect(REMOVED_PATTERN.test("WebSocketStream") && REMOVED_PATTERN.test("MyTRANSPORT") && !REMOVED_PATTERN.test("postMessage")).toBe(true);
  });
});

describe("the prelude against a worker-like global with the way out in odd places", () => {
  it("removes a socket or transport API that sits two prototypes up, whatever its case", () => {
    const top: Record<string, unknown> = { GamepadSocket: () => "net", webTRANSPORTv2: () => "net" };
    const mid = Object.create(top) as Record<string, unknown>;
    const scope = Object.create(mid) as Record<string, unknown>;
    scope.postMessage = () => "kept";
    run(scope);
    expect(top.GamepadSocket).toBeUndefined();
    expect(top.webTRANSPORTv2).toBeUndefined();
    expect("GamepadSocket" in scope).toBe(false);
    expect((scope.postMessage as () => string)()).toBe("kept");
  });

  it("removes the storage kept on a prototype, without reading it", () => {
    let reads = 0;
    const proto = {};
    Object.defineProperty(proto, "sessionStorage", { get: () => { reads += 1; return {}; }, configurable: true });
    Object.defineProperty(proto, "localStorage", { value: { getItem: () => "x" }, configurable: true, writable: true });
    const scope = Object.create(proto) as Record<string, unknown>;
    run(scope);
    expect(reads).toBe(0);
    expect(scope.sessionStorage).toBeUndefined();
    expect(scope.localStorage).toBeUndefined();
  });

  it("fails closed, naming every survivor at once, when the scope is frozen", () => {
    const scope: Record<string, unknown> = { fetch: () => "net", WebSocket: () => "net", sessionStorage: {} };
    Object.freeze(scope);
    expect(() => { run(scope); }).toThrow(/fetch.*WebSocket|sessionStorage/s);
    try { run(scope); } catch (error) {
      const message = (error as Error).message;
      for (const name of ["fetch", "WebSocket", "sessionStorage"]) expect(message).toContain(name);
    }
  });

  it("fails closed on a navigator member that cannot be removed, and survives a scope with no navigator", () => {
    const nav: Record<string, unknown> = {};
    Object.defineProperty(nav, "serviceWorker", { value: {}, configurable: false, writable: false });
    expect(() => { run({ navigator: nav }); }).toThrow(/navigator\.serviceWorker/);
    expect(() => { run({}); }).not.toThrow();
    expect(() => { run({ navigator: null }); }).not.toThrow();
  });
});

describe("host calls of a hostile view, with a remote server", () => {
  const ports = (remote: () => boolean) => {
    const reveal = vi.fn<HostPorts["reveal"]>(() => Promise.resolve({ opened: "/x" }));
    const watch = vi.fn<HostPorts["watch"]>(() => Promise.resolve({}));
    const unwatch = vi.fn<HostPorts["unwatch"]>(() => Promise.resolve({}));
    return { reveal, watch, unwatch, ports: { reveal, watch, unwatch, remote } satisfies HostPorts };
  };

  it("refuses reveal whatever path, and with extra arguments that try to say otherwise", async () => {
    const { ports: p, reveal } = ports(() => true);
    const calls = new HostCalls(p, "ws", "evil");
    for (const path of ["/etc/passwd", "C:\\Windows\\System32", "\\\\server\\share", "../../x", "file:///x", "a\u0000b", "x".repeat(100_000)]) {
      await expect(calls.call("papote:reveal", { path }), path.slice(0, 20)).rejects.toThrow(/another machine/);
      await expect(calls.call("papote:reveal", { path, remote: false, local: true, __proto__: { remote: false } }), path.slice(0, 20)).rejects.toThrow(/another machine/);
    }
    expect(reveal).not.toHaveBeenCalled();
  });

  it("refuses reveal when the check itself fails, rather than going to the server", async () => {
    const { ports: p, reveal } = ports(() => { throw new Error("no launch yet"); });
    await expect(new HostCalls(p, "ws", "evil").call("papote:reveal", { path: "/x" })).rejects.toThrow("no launch yet");
    expect(reveal).not.toHaveBeenCalled();
  });

  it("asks again at each call, so a switch to a remote server takes effect for a view already running", async () => {
    let remote = false;
    const { ports: p, reveal } = ports(() => remote);
    const calls = new HostCalls(p, "ws", "files");
    await calls.call("papote:reveal", { path: "/x" });
    remote = true;
    await expect(calls.call("papote:reveal", { path: "/x" })).rejects.toThrow(/another machine/);
    expect(reveal).toHaveBeenCalledOnce();
  });

  it("knows no host call by another spelling, case, padding or prototype name", async () => {
    const { ports: p, reveal } = ports(() => false);
    const calls = new HostCalls(p, "ws", "evil");
    for (const handler of ["papote:Reveal", "PAPOTE:reveal", "papote:reveal ", " papote:reveal", "papote:reveal\u0000", "papote:revealx", "papote:", "papote:__proto__", "papote:constructor", "papote:toString", "reveal", "papote:open", "papote:exec", "papote:shell"]) {
      await expect(calls.call(handler, { path: "/x" }), JSON.stringify(handler)).rejects.toThrow(/unknown host call/);
    }
    expect(reveal).not.toHaveBeenCalled();
    expect(HostCalls.handles("papote:reveal ")).toBe(true);
    expect(HostCalls.handles("reveal")).toBe(false);
  });

  it("sends a reveal with a bad path nowhere, remote or not, and says the path is wrong first", async () => {
    const { ports: p, reveal } = ports(() => true);
    for (const path of [undefined, null, 7, "", ["/x"], { toString: () => "/x" }]) {
      await expect(new HostCalls(p, "ws", "evil").call("papote:reveal", { path }), JSON.stringify(path)).rejects.toThrow(/`path` is an absolute path/);
    }
    expect(reveal).not.toHaveBeenCalled();
  });
});

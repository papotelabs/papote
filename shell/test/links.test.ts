import type { LinkResolveParams } from "@bindings/LinkResolveParams";
import type { LinkResolveResult } from "@bindings/LinkResolveResult";
import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";
import { IDLE_LINKS, RESOLVE_BATCH, createLinkCache, followConnection } from "../src/state/linkCache";
import { linkScheme, linksOf, splitLinks } from "../src/state/linkText";
import { parseIncoming } from "../src/api/incomingWire";

describe("finding links in a text", () => {
  it("reads [[link]], [[link|label]] and [label](link) of a plugin's scheme", () => {
    expect(splitLinks("See [[file:src/main.rs#16-17]] and [[file:a.md|the notes]], or [this](run:tests).")).toEqual([
      { t: "text", value: "See " },
      { t: "link", link: "file:src/main.rs#16-17", label: null },
      { t: "text", value: " and " },
      { t: "link", link: "file:a.md", label: "the notes" },
      { t: "text", value: ", or " },
      { t: "link", link: "run:tests", label: "this" },
      { t: "text", value: "." },
    ]);
  });

  it("leaves web addresses, the core's schemes written wrong, code and bare words as text", () => {
    // A valid `conversation:` or `show:` link is the shell's own chip (conversationLink.test.ts, showLink.test.ts).
    for (const text of ["[[https://x.dev]]", "[x](https://x.dev)", "[[conversation:nope]]", "[[show:#/files]]", "`[[file:a.rs]]`", "file:a.rs", "[[no scheme]]", "[[file:]]"]) {
      expect(splitLinks(text)).toEqual([{ t: "text", value: text }]);
    }
  });

  it("refuses a link with a control character or too long", () => {
    expect(splitLinks("[[file:a\u0007b]]")).toEqual([{ t: "text", value: "[[file:a\u0007b]]" }]);
    const long = `[[file:${"a".repeat(2100)}]]`;
    expect(splitLinks(long)).toEqual([{ t: "text", value: long }]);
  });

  it("lists the distinct links of several texts, in order", () => {
    expect(linksOf(["[[file:a]] [[file:b]]", "[[file:a]] [[wiki:Home]]"])).toEqual(["file:a", "file:b", "wiki:Home"]);
    expect(linkScheme("FILE:a")).toBe("file");
  });
});

const ok = (link: string) => ({ plugin: "files", route: `/w/dev/files/${link.slice(5)}`, title: link.slice(5) });

function fakeBackend() {
  const calls: LinkResolveParams[] = [];
  const request = (params: LinkResolveParams): Promise<LinkResolveResult> => {
    calls.push(params);
    return Promise.resolve({ results: params.links.map((l) => (l.startsWith("file:") ? ok(l) : { error: "no-owner" as const, scheme: l.split(":")[0] ?? "", offeredBy: [] })) });
  };
  return { calls, request };
}

describe("the link cache", () => {
  it("asks what one tick wants in one call per workspace and conversation, split at 200", async () => {
    const { calls, request } = fakeBackend();
    await createRoot(async (dispose) => {
      const cache = createLinkCache(request);
      const many = Array.from({ length: RESOLVE_BATCH + 5 }, (_, i) => `file:f${String(i)}`);
      const a = cache.resolve("dev", many.slice(0, 100), "c1");
      const b = cache.resolve("dev", many.slice(50), "c1");
      const c = cache.resolve("dev", ["wiki:Home"], null);
      expect(cache.get("dev", "file:f0")?.kind).toBe("pending");
      await Promise.all([a, b, c]);
      expect(calls.map((p) => [p.links.length, p.conversation])).toEqual([[RESOLVE_BATCH, "c1"], [5, "c1"], [1, undefined]]);
      expect(cache.get("dev", "file:f3")).toEqual({ kind: "resolved", link: ok("file:f3") });
      expect(cache.get("dev", "wiki:Home")?.kind).toBe("failed");
      // Cached: asked once for the session.
      await cache.resolve("dev", ["file:f3"]);
      expect(calls).toHaveLength(3);
      dispose();
    });
  });

  it("reads a failed or short answer as unavailable for every link of the batch", async () => {
    await createRoot(async (dispose) => {
      const cache = createLinkCache(() => Promise.reject(new Error("socket closed")));
      await cache.resolve("dev", ["file:a"]);
      expect(cache.get("dev", "file:a")).toEqual({ kind: "failed", failure: { error: "unavailable", message: "socket closed", offeredBy: [] } });
      const short = createLinkCache(() => Promise.resolve({ results: [] }));
      await short.resolve("dev", ["file:a"]);
      expect(short.get("dev", "file:a")?.kind).toBe("failed");
      dispose();
    });
  });

  it("drops entries on link.changed: links, schemes, or all of the plugin's", async () => {
    const { request } = fakeBackend();
    await createRoot(async (dispose) => {
      const cache = createLinkCache(request);
      await cache.resolve("dev", ["file:a", "file:b", "wiki:Home"]);
      cache.changed({ workspace: "dev", plugin: "files", links: ["file:a"] });
      expect(cache.get("dev", "file:a")).toBeUndefined();
      expect(cache.get("dev", "file:b")?.kind).toBe("resolved");
      cache.changed({ workspace: "other", plugin: "files" });
      expect(cache.get("dev", "file:b")?.kind).toBe("resolved");
      cache.changed({ workspace: "dev", plugin: "git" });
      expect(cache.get("dev", "file:b")?.kind).toBe("resolved");
      cache.changed({ workspace: "dev", plugin: "files" });
      expect(cache.get("dev", "file:b")).toBeUndefined();
      expect(cache.get("dev", "wiki:Home")?.kind).toBe("failed");
      await cache.resolve("dev", ["file:c"]);
      cache.changed({ workspace: "dev", plugin: "files", schemes: ["FILE"] });
      expect(cache.get("dev", "file:c")).toBeUndefined();
      dispose();
    });
  });

  it("ignores an answer for a link dropped while it was asked", async () => {
    let answer: (r: LinkResolveResult) => void = () => undefined;
    await createRoot(async (dispose) => {
      const cache = createLinkCache(() => new Promise((r) => { answer = r; }));
      const asked = cache.resolve("dev", ["file:a"]);
      await Promise.resolve();
      await Promise.resolve();
      cache.changed({ workspace: "dev", plugin: "files", links: ["file:a"] });
      answer({ results: [ok("file:a")] });
      await asked;
      expect(cache.get("dev", "file:a")).toBeUndefined();
      dispose();
    });
  });

  it("drops a removed plugin's entries, and no-owner ones when a plugin comes", async () => {
    const { request } = fakeBackend();
    await createRoot(async (dispose) => {
      const cache = createLinkCache(request);
      await cache.resolve("dev", ["file:a", "wiki:Home"]);
      cache.pluginsAre("dev", new Set(["files"]), false);
      expect(cache.get("dev", "file:a")?.kind).toBe("resolved");
      expect(cache.get("dev", "wiki:Home")?.kind).toBe("failed");
      cache.pluginsAre("dev", new Set(["files", "wiki"]), true);
      expect(cache.get("dev", "wiki:Home")).toBeUndefined();
      cache.pluginsAre("dev", new Set(["wiki"]), false);
      expect(cache.get("dev", "file:a")).toBeUndefined();
      dispose();
    });
  });
});

describe("link.changed on the wire", () => {
  it("is read with its lists, and dropped when malformed", () => {
    expect(parseIncoming(JSON.stringify({ jsonrpc: "2.0", method: "link.changed", params: { workspace: "dev", plugin: "files", schemes: ["file"], links: [3] } })))
      .toEqual({ kind: "link-changed", change: { workspace: "dev", plugin: "files", schemes: ["file"] } });
    expect(parseIncoming(JSON.stringify({ jsonrpc: "2.0", method: "link.changed", params: { plugin: "files" } }))).toBeNull();
  });
});

describe("the link cache over a reconnect and a long session", () => {
  it("asks again, once the connection is ready, a link that failed while it was down", async () => {
    let down = true;
    const handlers: { ready: (() => void)[] } = { ready: [] };
    await createRoot(async (dispose) => {
      const cache = createLinkCache((params) => (down ? Promise.reject(new Error("disconnected")) : Promise.resolve({ results: params.links.map(ok) })));
      followConnection(cache, { onReady: (h) => handlers.ready.push(h), onLinkChanged: () => undefined });
      await cache.resolve("dev", ["file:a"]);
      expect(cache.get("dev", "file:a")?.kind).toBe("failed");
      down = false;
      for (const h of handlers.ready) h();
      expect(cache.get("dev", "file:a")).toBeUndefined();
      await cache.resolve("dev", ["file:a"]);
      expect(cache.get("dev", "file:a")).toEqual({ kind: "resolved", link: ok("file:a") });
      dispose();
    });
  });

  it("keeps what drawn text holds, and only the last IDLE_LINKS of the rest", async () => {
    const { request } = fakeBackend();
    await createRoot(async (dispose) => {
      const cache = createLinkCache(request);
      const links = Array.from({ length: IDLE_LINKS + 10 }, (_, i) => `file:f${String(i)}`);
      const release = cache.retain("dev", ["file:f0"]);
      await cache.resolve("dev", links);
      await Promise.resolve();
      // f0 is held; of the 1009 others, f1..f9 were let go first and are dropped.
      expect(cache.get("dev", "file:f0")?.kind).toBe("resolved");
      expect(cache.get("dev", "file:f1")).toBeUndefined();
      expect(cache.get("dev", "file:f9")).toBeUndefined();
      expect(cache.get("dev", "file:f10")?.kind).toBe("resolved");
      expect(cache.get("dev", `file:f${String(IDLE_LINKS + 9)}`)?.kind).toBe("resolved");
      // Let go, f0 is the newest idle entry: the oldest one goes in its place.
      release();
      await Promise.resolve();
      expect(cache.get("dev", "file:f0")?.kind).toBe("resolved");
      expect(cache.get("dev", "file:f10")).toBeUndefined();
      dispose();
    });
  });
});

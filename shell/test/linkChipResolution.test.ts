import type { LinkResolveParams } from "@bindings/LinkResolveParams";
import type { LinkResolveResult } from "@bindings/LinkResolveResult";
import { createComponent, createRoot, createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { createLinkCache } from "../src/state/linkCache";
// state/links wires the socket and the router, which need a page: the chip is tested with its own cache.
vi.mock("../src/state/links", () => ({ linkCache: {} }));
import { LinkScopeContext, useLinkResolution } from "../src/ui/links/linkContext";

// A view's `ui-link` (and any chip no text batches for) used to stay pending for ever: only
// LinkedText asked the cache. The chip now calls useLinkResolution for its own link.

function setup() {
  const calls: LinkResolveParams[] = [];
  const cache = createLinkCache((params): Promise<LinkResolveResult> => {
    calls.push(params);
    return Promise.resolve({ results: params.links.map((l) => ({ plugin: "files", route: `/w/dev/files/${l.slice(5)}`, title: l.slice(5) })) });
  });
  return { calls, cache };
}

/** Runs `body` where the scope reads workspace `ws`, as a view's nodes do. */
function inScope<T>(ws: () => string | null, body: () => T): T {
  let out!: T;
  createComponent(LinkScopeContext.Provider, {
    value: { workspace: ws, conversation: () => null, plugins: () => undefined },
    get children() {
      out = body();
      return null;
    },
  });
  return out;
}

const tick = () => new Promise<void>((r) => { setTimeout(r, 0); });

describe("useLinkResolution", () => {
  it("asks the links of several chips drawn in one update in one call", async () => {
    const { calls, cache } = setup();
    await createRoot(async (dispose) => {
      inScope(() => "dev", () => {
        useLinkResolution(() => ["file:a.md"], cache);
        useLinkResolution(() => ["file:b.md"], cache);
        useLinkResolution(() => ["file:a.md"], cache);
      });
      await tick();
      expect(calls).toEqual([{ workspace: "dev", links: ["file:a.md", "file:b.md"] }]);
      expect(cache.get("dev", "file:a.md")?.kind).toBe("resolved");
      dispose();
    });
  });

  it("asks no owner for the shell's own links, show: and conversation:", async () => {
    const { calls, cache } = setup();
    await createRoot(async (dispose) => {
      inScope(() => "dev", () => { useLinkResolution(() => ["conversation:c_1", "show:/w/dev#bell", "file:a.md", "conversation:c_1#m_2"], cache); });
      await tick();
      expect(calls).toEqual([{ workspace: "dev", links: ["file:a.md"] }]);
      expect(cache.get("dev", "conversation:c_1")).toBeUndefined();
      dispose();
    });
  });

  it("asks nothing outside a workspace, then asks once there is one", async () => {
    const { calls, cache } = setup();
    await createRoot(async (dispose) => {
      const [ws, setWs] = createSignal<string | null>(null);
      inScope(ws, () => { useLinkResolution(() => ["file:a.md"], cache); });
      await tick();
      expect(calls).toEqual([]);
      setWs("dev");
      await tick();
      expect(calls).toHaveLength(1);
      dispose();
    });
  });

  it("asks again a link dropped from the cache", async () => {
    const { calls, cache } = setup();
    await createRoot(async (dispose) => {
      inScope(() => "dev", () => { useLinkResolution(() => ["file:a.md"], cache); });
      await tick();
      cache.changed({ workspace: "dev", plugin: "files", links: ["file:a.md"] });
      await tick();
      expect(calls).toHaveLength(2);
      dispose();
    });
  });
});

// The cache of answers by key (state/promiseCache.ts) the view sources, plugin images and remote
// logos share: most recent last, the oldest past the cap evicted, a failure or a refused value not
// kept, and a late failure never evicting a newer entry put under its key.

import { describe, expect, it } from "vitest";
import { createPromiseCache } from "../src/state/promiseCache";

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}
const flush = () => new Promise((r) => setTimeout(r, 0));

describe("createPromiseCache", () => {
  it("answers the same promise for a key until it is forgotten", async () => {
    const cache = createPromiseCache<string>();
    let loads = 0;
    const load = () => { loads += 1; return Promise.resolve(`v${loads}`); };
    const first = cache.get("a", load);
    expect(cache.get("a", load)).toBe(first);
    expect(loads).toBe(1);
    cache.forget((k) => k === "a");
    expect(await cache.get("a", load)).toBe("v2");
  });

  it("forgets a failure and a refused value, so the next ask tries again", async () => {
    const cache = createPromiseCache<string | null>({ keep: (v) => v !== null });
    const failed = cache.get("x", () => Promise.reject(new Error("offline")));
    await failed.catch(() => undefined);
    await flush();
    expect(cache.size).toBe(0);
    await cache.get("y", () => Promise.resolve(null));
    await flush();
    expect(cache.size).toBe(0);
    await cache.get("z", () => Promise.resolve("ok"));
    await flush();
    expect(cache.size).toBe(1);
  });

  it("never evicts a newer entry when an older load under the same key fails late", async () => {
    const cache = createPromiseCache<string>();
    const old = deferred<string>();
    void cache.get("k", () => old.promise);
    // Forgotten (a reload) and asked again before the old one answered.
    cache.forget(() => true);
    const fresh = deferred<string>();
    const newer = cache.get("k", () => fresh.promise);
    old.reject(new Error("lost"));
    await flush();
    let loads = 0;
    expect(cache.get("k", () => { loads += 1; return Promise.resolve("again"); })).toBe(newer);
    expect(loads).toBe(0);
  });

  it("keeps the most recently used and evicts the oldest past its cap", () => {
    const cache = createPromiseCache<number>({ max: 2 });
    const a = cache.get("a", () => Promise.resolve(1));
    void cache.get("b", () => Promise.resolve(2));
    // "a" used again: "b" is now the oldest.
    expect(cache.get("a", () => Promise.resolve(9))).toBe(a);
    void cache.get("c", () => Promise.resolve(3));
    let reloaded = false;
    void cache.get("b", () => { reloaded = true; return Promise.resolve(2); });
    expect(reloaded).toBe(true);
    expect(cache.size).toBe(2);
  });

  it("hooks what empties it at the first ask only", () => {
    const hooks: (() => void)[] = [];
    const cache = createPromiseCache<number>({ forgetOn: (clear) => { hooks.push(clear); } });
    expect(hooks).toHaveLength(0);
    void cache.get("a", () => Promise.resolve(1));
    void cache.get("b", () => Promise.resolve(2));
    expect(hooks).toHaveLength(1);
    hooks[0]?.();
    expect(cache.size).toBe(0);
  });
});

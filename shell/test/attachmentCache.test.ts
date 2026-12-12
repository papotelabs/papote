import type { AttachmentGetResult } from "@bindings/AttachmentGetResult";
import { describe, expect, it } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { createAttachmentCache } from "../src/state/attachmentCache";

function server(answers: Record<string, AttachmentGetResult | Error> = {}) {
  const asked: string[] = [];
  const fetch = (conversation: string, attachment: string): Promise<AttachmentGetResult> => {
    asked.push(`${conversation}/${attachment}`);
    const a = answers[attachment] ?? { mime: "image/png", data: "aGVsbG8=" };
    return a instanceof Error ? Promise.reject(a) : Promise.resolve(a);
  };
  return { fetch, asked };
}

describe("the sent images' cache", () => {
  it("asks once, then answers from the cache", async () => {
    const s = server();
    const cache = createAttachmentCache(s.fetch);
    expect(await cache.get("c1", "a_1")).toEqual({ kind: "ready", src: "data:image/png;base64,aGVsbG8=" });
    expect(await cache.get("c1", "a_1")).toEqual({ kind: "ready", src: "data:image/png;base64,aGVsbG8=" });
    expect(s.asked).toEqual(["c1/a_1"]);
  });

  it("shares one request between views asking at once", async () => {
    const s = server();
    const cache = createAttachmentCache(s.fetch);
    const [a, b] = await Promise.all([cache.get("c1", "a_1"), cache.get("c1", "a_1")]);
    expect(a).toEqual(b);
    expect(s.asked).toHaveLength(1);
  });

  it("remembers an image the server no longer has as gone", async () => {
    const s = server({ a_1: new RpcFailure({ code: codes.notFound, message: "unknown attachment", data: { reason: "unknown-attachment" } }) });
    const cache = createAttachmentCache(s.fetch);
    expect(await cache.get("c1", "a_1")).toEqual({ kind: "gone" });
    expect(await cache.get("c1", "a_1")).toEqual({ kind: "gone" });
    expect(s.asked).toHaveLength(1);
  });

  it("does not keep another failure, so a later view asks again", async () => {
    const s = server({ a_1: new RpcFailure({ code: codes.disconnected, message: "closed" }) });
    const cache = createAttachmentCache(s.fetch);
    expect(await cache.get("c1", "a_1")).toEqual({ kind: "failed" });
    await cache.get("c1", "a_1");
    expect(s.asked).toHaveLength(2);
  });

  it("refuses an answer that is not one of the four types or not base64", async () => {
    const s = server({
      a_1: { mime: "image/svg+xml" as "image/png", data: "aGVsbG8=" },
      a_2: { mime: "image/png", data: "\"><script>" },
    });
    const cache = createAttachmentCache(s.fetch);
    expect(await cache.get("c1", "a_1")).toEqual({ kind: "failed" });
    expect(await cache.get("c1", "a_2")).toEqual({ kind: "failed" });
  });

  it("drops the least recently used past its size", async () => {
    const s = server({
      a_1: { mime: "image/png", data: "A".repeat(40) },
      a_2: { mime: "image/png", data: "B".repeat(40) },
      a_3: { mime: "image/png", data: "C".repeat(40) },
    });
    // Each data URL is 62 characters: two fit in 130.
    const cache = createAttachmentCache(s.fetch, 130);
    await cache.get("c1", "a_1");
    await cache.get("c1", "a_2");
    await cache.get("c1", "a_1"); // a_1 used again: a_2 is now the oldest
    await cache.get("c1", "a_3");
    expect(cache.has("a_1")).toBe(true);
    expect(cache.has("a_2")).toBe(false);
    expect(cache.has("a_3")).toBe(true);
    expect(cache.size()).toBeLessThanOrEqual(130);
  });

  it("drops the oldest gone entries past its number of entries, though they weigh nothing", async () => {
    const gone = new RpcFailure({ code: codes.notFound, message: "gone" });
    const s = server({ g_1: gone, g_2: gone, g_3: gone });
    const cache = createAttachmentCache(s.fetch, 1000, 2);
    for (const id of ["g_1", "g_2", "g_3"]) await cache.get("c1", id);
    expect(["g_1", "g_2", "g_3"].map((id) => cache.has(id))).toEqual([false, true, true]);
  });

  it("serves an image the composer seeded without asking", async () => {
    const s = server();
    const cache = createAttachmentCache(s.fetch);
    cache.put("a_9", "data:image/png;base64,AAAA");
    expect(await cache.get("c1", "a_9")).toEqual({ kind: "ready", src: "data:image/png;base64,AAAA" });
    expect(s.asked).toEqual([]);
  });
});

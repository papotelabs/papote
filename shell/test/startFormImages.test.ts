// @vitest-environment jsdom
// The New conversation form's images (ui/dock/StartForm.tsx `shrink`): shrunk or refused with the
// composer's limits before a thumbnail is made, so a large file is never held whole as a `data:` URL.

import { describe, expect, it, vi } from "vitest";
import { LIMITS, WORDS } from "../src/state/images";

const fakes = vi.hoisted(() => ({ encoded: 0 }));

vi.mock("../src/state/imageCodec", () => ({
  browserCodec: {
    decode: () => Promise.resolve({
      width: 9000,
      height: 9000,
      encode: () => Promise.resolve(new Uint8Array(fakes.encoded)),
      close: () => undefined,
    }),
  },
}));

const { shrink } = await import("../src/ui/dock/StartForm");

/** A PNG's first bytes, then `size` more. */
function png(size: number): Blob {
  return new Blob([new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), new Uint8Array(size)], { type: "image/png" });
}

describe("an image of the New conversation form", () => {
  it("is refused when even shrunk it is over the limit", async () => {
    fakes.encoded = LIMITS.bytes + 1;
    expect(await shrink(png(LIMITS.bytes * 4))).toEqual({ ok: false, error: WORDS.tooBig });
  });

  it("is shrunk to what the composer would send, its thumbnail made from that", async () => {
    fakes.encoded = 1000;
    const r = await shrink(png(LIMITS.bytes * 4));
    expect(r.ok).toBe(true);
    if (!r.ok) return;
    expect(r.blob.size).toBe(1000);
    expect(r.src.startsWith("data:image/png;base64,")).toBe(true);
  });

  it("is refused with a reason when its bytes cannot be read", async () => {
    const unreadable = png(10);
    unreadable.slice = () => ({ arrayBuffer: () => Promise.reject(new Error("gone")) }) as unknown as Blob;
    expect(await shrink(unreadable)).toEqual({ ok: false, error: WORDS.unreadable });
  });

  it("is refused when it is not an image by its first bytes", async () => {
    expect(await shrink(new Blob(["not an image"], { type: "image/png" }))).toEqual({ ok: false, error: WORDS.notImage });
  });
});

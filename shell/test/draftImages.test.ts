import type { AttachmentAddParams } from "@bindings/AttachmentAddParams";
import type { AttachmentInfo } from "@bindings/AttachmentInfo";
import { describe, expect, it } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { createDraftImages, prepareImage, type DraftImagePorts } from "../src/state/draftImages";
import type { Decoded, ImageCodec } from "../src/state/imageCodec";
import { LIMITS, WORDS, pastedImages } from "../src/state/images";

const PNG_HEAD = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];

/** A PNG's first bytes, padded to `size`; the fake codec reads its pixels from `sizes`. */
function png(size = 32, name = "shot.png"): File {
  const b = new Uint8Array(size);
  b.set(PNG_HEAD);
  return new File([b], name, { type: "image/png" });
}

/** A fake decoder: each blob decodes to the size given, or fails when it is in `broken`. */
function fakeCodec(sizes: Map<Blob, [number, number]>, broken = new Set<Blob>(), encoded = { png: 1000, jpeg: 500 }) {
  const calls: { width: number; height: number; mime: string }[] = [];
  const codec: ImageCodec = {
    decode(blob) {
      if (broken.has(blob)) return Promise.resolve(null);
      const [width, height] = sizes.get(blob) ?? [100, 50];
      const decoded: Decoded = {
        width,
        height,
        encode(w, h, mime) {
          calls.push({ width: w, height: h, mime });
          return Promise.resolve(new Uint8Array(mime === "image/png" ? encoded.png : encoded.jpeg));
        },
        close() {},
      };
      return Promise.resolve(decoded);
    },
  };
  return { codec, calls };
}

function harness(codec: ImageCodec = fakeCodec(new Map()).codec, failAdd?: (p: AttachmentAddParams) => unknown) {
  const added: AttachmentAddParams[] = [];
  const removed: string[] = [];
  let n = 0;
  const ports: DraftImagePorts = {
    codec,
    add(params) {
      added.push(params);
      const refusal = failAdd?.(params);
      if (refusal) return Promise.reject(refusal instanceof Error ? refusal : new Error("refused"));
      const info: AttachmentInfo = { id: `a_${++n}`, mime: "image/png", width: 100, height: 50, size: 32 };
      return Promise.resolve({ attachment: info });
    },
    remove(id) {
      removed.push(id);
      return Promise.resolve({});
    },
    errorText: (e) => (e instanceof Error ? e.message : "?"),
  };
  return { draft: createDraftImages(ports), added, removed };
}

const OK = { ok: true } as const;

describe("paste and drop", () => {
  it("uploads a pasted image as base64 without a prefix, and makes it ready", async () => {
    const { draft, added } = harness();
    const file = png();
    const pasted = pastedImages({ getData: () => "", files: [file] });
    await draft.attach("c1", pasted, "paste", OK);
    expect(added).toHaveLength(1);
    expect(added[0]).toMatchObject({ conversation: "c1", mime: "image/png", name: "shot.png" });
    expect(added[0]?.data.startsWith("data:")).toBe(false);
    expect(atob(added[0]?.data ?? "")).toHaveLength(32);
    const [image] = draft.imagesOf("c1");
    expect(image).toMatchObject({ state: "ready", attachment: "a_1", width: 100, height: 50 });
    expect(image?.src?.startsWith("data:image/png;base64,")).toBe(true);
    expect(draft.ready("c1").map((i) => i.attachment)).toEqual(["a_1"]);
    expect(draft.noticeOf("c1")).toBeNull();
  });

  it("is uploading until the server answers: Send waits", async () => {
    let answer: () => void = () => undefined;
    const draft = createDraftImages({
      codec: fakeCodec(new Map()).codec,
      add: () => new Promise((resolve) => {
        answer = () => { resolve({ attachment: { id: "a_1", mime: "image/png", width: 100, height: 50, size: 32 } }); };
      }),
      remove: () => Promise.resolve({}),
      errorText: () => "?",
    });
    const done = draft.attach("c1", [png()], "paste", OK);
    while (draft.imagesOf("c1")[0]?.src == null) await new Promise((r) => setTimeout(r, 0));
    expect(draft.uploading("c1")).toBe(true);
    expect(draft.ready("c1")).toHaveLength(0);
    answer();
    await done;
    expect(draft.uploading("c1")).toBe(false);
    expect(draft.ready("c1")).toHaveLength(1);
  });

  it("ignores a pasted file that is not an image, silently", async () => {
    const { draft, added } = harness();
    await draft.attach("c1", [new Blob(["<svg/>"], { type: "image/svg+xml" })], "paste", OK);
    expect(added).toHaveLength(0);
    expect(draft.imagesOf("c1")).toHaveLength(0);
    expect(draft.noticeOf("c1")).toBeNull();
  });

  it("says so for a dropped file that is not an image, and still attaches the images", async () => {
    const { draft, added } = harness();
    await draft.attach("c1", [new Blob(["a,b"], { type: "text/csv" }), png()], "drop", OK);
    expect(draft.noticeOf("c1")).toBe(WORDS.notImage);
    expect(added).toHaveLength(1);
    expect(draft.imagesOf("c1")).toHaveLength(1);
  });

  it("judges by the first bytes, not the declared type", async () => {
    const { draft, added } = harness();
    await draft.attach("c1", [new File(["GIF89a......"], "a.png", { type: "image/png" })], "drop", OK);
    expect(added[0]?.mime).toBe("image/gif");
  });
});

describe("refusals and limits", () => {
  it("refuses everything for a model that reads no images, with the given words", async () => {
    const { draft, added } = harness();
    await draft.attach("c1", [png()], "paste", { ok: false, reason: "Demo cannot read images" });
    expect(draft.noticeOf("c1")).toBe("Demo cannot read images");
    expect(added).toHaveLength(0);
    expect(draft.imagesOf("c1")).toHaveLength(0);
  });

  it("takes 8 images per message and refuses the rest", async () => {
    const { draft, added } = harness();
    await draft.attach("c1", Array.from({ length: 6 }, () => png()), "drop", OK);
    await draft.attach("c1", Array.from({ length: 4 }, () => png()), "drop", OK);
    expect(draft.imagesOf("c1")).toHaveLength(LIMITS.perMessage);
    expect(added).toHaveLength(LIMITS.perMessage);
    expect(draft.noticeOf("c1")).toBe(WORDS.tooMany);
  });

  it("does not count failed images against the limit", async () => {
    const { draft } = harness(undefined, () => new Error("over the limit"));
    await draft.attach("c1", Array.from({ length: 8 }, () => png()), "drop", OK);
    await draft.attach("c1", [png()], "drop", OK);
    expect(draft.imagesOf("c1").filter((i) => i.state === "failed")).toHaveLength(9);
  });

  it("refuses an image that does not decode, before uploading it", async () => {
    const file = png();
    const { codec } = fakeCodec(new Map(), new Set([file]));
    const { draft, added } = harness(codec);
    await draft.attach("c1", [file], "paste", OK);
    expect(added).toHaveLength(0);
    expect(draft.imagesOf("c1")[0]).toMatchObject({ state: "failed", error: WORDS.unreadable });
  });

  it("shows the server's refusal on the thumbnail", async () => {
    const refusal = new RpcFailure({ code: codes.invalidParams, message: "the image is 9000×10 pixels" });
    const { draft } = harness(undefined, () => refusal);
    await draft.attach("c1", [png()], "paste", OK);
    expect(draft.imagesOf("c1")[0]).toMatchObject({ state: "failed", error: "the image is 9000×10 pixels" });
    expect(draft.ready("c1")).toHaveLength(0);
  });
});

describe("prepareImage: the shrink", () => {
  it("sends an image within the limits as it is, in its own type", async () => {
    const file = png();
    const { codec, calls } = fakeCodec(new Map([[file, [2576, 1000]]]));
    const out = await prepareImage(file, "image/png", codec);
    expect(out).toMatchObject({ ok: true, mime: "image/png", width: 2576, height: 1000 });
    expect(calls).toHaveLength(0);
  });

  it("shrinks a longer side over 2576 px and re-encodes as PNG", async () => {
    const file = png();
    const { codec, calls } = fakeCodec(new Map([[file, [5152, 2000]]]));
    const out = await prepareImage(file, "image/jpeg", codec);
    expect(out).toMatchObject({ ok: true, mime: "image/png", width: 2576, height: 1000 });
    expect(calls).toEqual([{ width: 2576, height: 1000, mime: "image/png" }]);
  });

  it("falls back to JPEG when the PNG is still over 5 MiB, and refuses past that", async () => {
    const file = png();
    const big = fakeCodec(new Map([[file, [6000, 3000]]]), new Set(), { png: LIMITS.bytes + 1, jpeg: 100 });
    expect(await prepareImage(file, "image/png", big.codec)).toMatchObject({ ok: true, mime: "image/jpeg", width: 2576 });
    const huge = fakeCodec(new Map([[file, [6000, 3000]]]), new Set(), { png: LIMITS.bytes + 1, jpeg: LIMITS.bytes + 1 });
    expect(await prepareImage(file, "image/png", huge.codec)).toEqual({ ok: false, error: WORDS.tooBig });
  });

  it("re-encodes an image over 5 MiB though small enough in pixels", async () => {
    const file = png(LIMITS.bytes + 1);
    const { codec, calls } = fakeCodec(new Map([[file, [800, 600]]]));
    expect(await prepareImage(file, "image/png", codec)).toMatchObject({ ok: true, width: 800, height: 600 });
    expect(calls[0]).toEqual({ width: 800, height: 600, mime: "image/png" });
  });
});

describe("removing", () => {
  it("removes a ready image from the draft and the server", async () => {
    const { draft, removed } = harness();
    await draft.attach("c1", [png(), png()], "drop", OK);
    const first = draft.imagesOf("c1")[0];
    draft.remove("c1", first?.key ?? "");
    expect(draft.imagesOf("c1").map((i) => i.attachment)).toEqual(["a_2"]);
    expect(removed).toEqual(["a_1"]);
  });

  it("removes from the server an image taken out while it uploaded", async () => {
    let release: () => void = () => undefined;
    const gate = new Promise<void>((r) => { release = r; });
    const { codec } = fakeCodec(new Map());
    const slow: ImageCodec = { decode: async (b) => { await gate; return codec.decode(b); } };
    const { draft, removed, added } = harness(slow);
    const done = draft.attach("c1", [png()], "paste", OK);
    await new Promise((r) => setTimeout(r, 0));
    const key = draft.imagesOf("c1")[0]?.key ?? "";
    draft.remove("c1", key);
    release();
    await done;
    // Removed before its upload: never sent at all.
    expect(added).toHaveLength(0);
    expect(removed).toEqual([]);
    expect(draft.imagesOf("c1")).toHaveLength(0);
  });

  it("removes from the server an image the server took after the ✕", async () => {
    let answer: () => void = () => undefined;
    const removed: string[] = [];
    const draft = createDraftImages({
      codec: fakeCodec(new Map()).codec,
      add: () => new Promise((resolve) => {
        answer = () => { resolve({ attachment: { id: "a_late", mime: "image/png", width: 1, height: 1, size: 1 } }); };
      }),
      remove: (id) => { removed.push(id); return Promise.resolve({}); },
      errorText: () => "?",
    });
    const done = draft.attach("c1", [png()], "paste", OK);
    while (draft.imagesOf("c1")[0]?.src == null) await new Promise((r) => setTimeout(r, 0));
    draft.remove("c1", draft.imagesOf("c1")[0]?.key ?? "");
    answer();
    await done;
    expect(removed).toEqual(["a_late"]);
    expect(draft.imagesOf("c1")).toHaveLength(0);
  });

  it("starts the draft again empty after a send, per conversation", async () => {
    const { draft } = harness();
    await draft.attach("c1", [png()], "paste", OK);
    await draft.attach("c2", [png()], "paste", OK);
    draft.clear("c1");
    expect(draft.imagesOf("c1")).toHaveLength(0);
    expect(draft.imagesOf("c2")).toHaveLength(1);
  });

  it("after a send, keeps an image attached while it went", async () => {
    const { draft } = harness();
    await draft.attach("c1", [png()], "paste", OK);
    const sent = new Set(draft.ready("c1").map((i) => i.key));
    await draft.attach("c1", [png()], "paste", OK);
    draft.sent("c1", sent);
    expect(draft.imagesOf("c1")).toHaveLength(1);
    expect(sent.has(draft.imagesOf("c1")[0]?.key ?? "")).toBe(false);
  });
});

describe("images restored from a queued message taken back", () => {
  const image = (id: string) => ({ attachment: id, mime: "image/png" as const, width: 10, height: 5, src: null });

  it("come back ready, after those already there, and draw once their bytes are read", async () => {
    const { draft } = harness();
    await draft.attach("c1", [png()], "paste", OK);
    const keys = draft.restore("c1", [image("a_q1"), image("a_q2")]);
    expect(draft.imagesOf("c1").map((i) => i.attachment)).toEqual(["a_1", "a_q1", "a_q2"]);
    expect(draft.ready("c1").map((i) => i.attachment)).toEqual(["a_1", "a_q1", "a_q2"]);
    draft.showImage("c1", keys[0] ?? "", "data:image/png;base64,AA");
    expect(draft.imagesOf("c1")[1]?.src).toBe("data:image/png;base64,AA");
  });

  it("past the limit per message, let the rest go on the server and say so", () => {
    const { draft, removed } = harness();
    const many = Array.from({ length: LIMITS.perMessage + 2 }, (_, i) => image(`a_q${i}`));
    const keys = draft.restore("c1", many);
    expect(keys).toHaveLength(LIMITS.perMessage);
    expect(removed).toEqual([`a_q${LIMITS.perMessage}`, `a_q${LIMITS.perMessage + 1}`]);
    expect(draft.noticeOf("c1")).toBe(WORDS.tooMany);
  });
});

describe("an image whose bytes cannot be read", () => {
  it("fails with a reason when the decoder throws, and Send is no longer blocked", async () => {
    const codec: ImageCodec = { decode: () => Promise.reject(new Error("read failed")) };
    const { draft, added } = harness(codec);
    await draft.attach("c1", [png()], "pick", OK);
    expect(draft.imagesOf("c1")[0]).toMatchObject({ state: "failed", error: WORDS.unreadable });
    expect(draft.uploading("c1")).toBe(false);
    expect(added).toHaveLength(0);
  });

  it("is refused with a notice when its first bytes cannot be read, without a rejection", async () => {
    const { draft } = harness();
    const file = png();
    file.slice = () => ({ arrayBuffer: () => Promise.reject(new Error("gone")) }) as unknown as Blob;
    await expect(draft.attach("c1", [file], "pick", OK)).resolves.toBeUndefined();
    expect(draft.noticeOf("c1")).toBe(WORDS.unreadable);
    expect(draft.imagesOf("c1")).toEqual([]);
  });
});

describe("a deleted conversation's draft images", () => {
  it("are let go with drop, their data URLs with them", async () => {
    const { draft } = harness();
    await draft.attach("c1", [png()], "pick", OK);
    await draft.attach("c2", [png()], "pick", OK);
    draft.drop("c1");
    expect(draft.imagesOf("c1")).toEqual([]);
    expect(draft.imagesOf("c2")).toHaveLength(1);
  });
});

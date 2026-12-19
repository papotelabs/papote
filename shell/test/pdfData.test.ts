// A `ui-pdf`'s document read in slices (plugins/pdfData.ts): `source` called with `{ ...args,
// offset, length }` until `size` bytes came; partial slices asked again from where they stopped;
// a wrong size, bad base64, a document over the cap, a handler's error and an endless handler
// refused; an aborted read makes no more calls.

import { describe, expect, it, vi } from "vitest";
import { RpcFailure } from "../src/api/rpc";
import { decodeInto, fetchPdf, type PdfCall } from "../src/plugins/pdfData";
import { HANDLER_ERROR } from "../src/plugins/runtimeErrors";

/** A file of `size` bytes, each its own offset modulo 251. */
const fileOf = (size: number) => Uint8Array.from({ length: size }, (_, i) => i % 251);
const b64 = (bytes: Uint8Array) => btoa(String.fromCharCode(...bytes));

/** A handler serving `file`, answering at most `most` bytes a call (all it is asked by default). */
function serving(file: Uint8Array, most = Number.POSITIVE_INFINITY) {
  return vi.fn<PdfCall>((_handler, args) => {
    const offset = Number(args.offset);
    const length = Math.min(Number(args.length), most);
    return Promise.resolve({ data: b64(file.subarray(offset, offset + length)), size: file.length });
  });
}

describe("fetchPdf", () => {
  it("reads a document in slices, passing args with offset and length, the last slice only what is left", async () => {
    const file = fileOf(25);
    const call = serving(file);
    const got = await fetchPdf(call, "file.pdf", { path: "a.pdf", offset: "theirs" }, { chunk: 10 });
    expect(got).toEqual({ ok: true, bytes: file });
    expect(call.mock.calls).toEqual([
      ["file.pdf", { path: "a.pdf", offset: 0, length: 10 }],
      ["file.pdf", { path: "a.pdf", offset: 10, length: 10 }],
      ["file.pdf", { path: "a.pdf", offset: 20, length: 5 }],
    ]);
  });

  it("reads a document smaller than one slice in one call, with the contract's slice by default", async () => {
    const file = fileOf(7);
    const call = serving(file);
    expect(await fetchPdf(call, "pdf", {})).toEqual({ ok: true, bytes: file });
    expect(call).toHaveBeenCalledWith("pdf", { offset: 0, length: 2_097_152 });
  });

  it("asks again from where a shorter slice stopped", async () => {
    const file = fileOf(20);
    const call = serving(file, 7);
    expect(await fetchPdf(call, "pdf", {}, { chunk: 10 })).toEqual({ ok: true, bytes: file });
    expect(call.mock.calls.map(([, a]) => [a.offset, a.length])).toEqual([[0, 10], [7, 10], [14, 6]]);
  });

  it("answers an empty document as no bytes, after one call", async () => {
    const call = serving(new Uint8Array(0));
    expect(await fetchPdf(call, "pdf", {})).toEqual({ ok: true, bytes: new Uint8Array(0) });
    expect(call).toHaveBeenCalledTimes(1);
  });

  it("refuses a size that changed between slices", async () => {
    let size = 20;
    const call = vi.fn<PdfCall>(() => Promise.resolve({ data: b64(fileOf(10)), size: size++ }));
    expect(await fetchPdf(call, "pdf", {}, { chunk: 10 })).toMatchObject({ ok: false, code: "changed" });
  });

  it("refuses a slice that is not base64, or not { data, size }", async () => {
    expect(await fetchPdf(() => Promise.resolve({ data: "AA\"x", size: 3 }), "pdf", {})).toMatchObject({ ok: false, code: "bad-base64" });
    expect(await fetchPdf(() => Promise.resolve("AAAA"), "pdf", {})).toMatchObject({ ok: false, code: "bad-answer" });
  });

  it("refuses a document over the cap at its first answer, asking nothing more", async () => {
    const call = serving(fileOf(30));
    expect(await fetchPdf(call, "pdf", {}, { chunk: 10, max: 29 })).toMatchObject({ ok: false, code: "too-large" });
    expect(call).toHaveBeenCalledTimes(1);
  });

  it("refuses a handler that gives no bytes before the end, or takes too many calls", async () => {
    const empty = vi.fn<PdfCall>(() => Promise.resolve({ data: "", size: 9 }));
    expect(await fetchPdf(empty, "pdf", {})).toMatchObject({ ok: false, code: "bad-answer" });
    const slow = serving(fileOf(12), 3);
    expect(await fetchPdf(slow, "pdf", {}, { calls: 3 })).toEqual({ ok: false, code: "bad-answer", message: "The handler took more than 3 calls to give the document." });
    expect(slow).toHaveBeenCalledTimes(3);
  });

  it("passes on the handler's own error, and a thrown one as an exception", async () => {
    const failed = () => Promise.reject(new RpcFailure({ code: HANDLER_ERROR, message: "handler failed", data: { code: "not-found", message: "No such file." } }));
    expect(await fetchPdf(failed, "pdf", {})).toEqual({ ok: false, code: "not-found", message: "No such file." });
    expect(await fetchPdf(() => Promise.reject(new Error("boom")), "pdf", {})).toEqual({ ok: false, code: "exception", message: "boom" });
  });

  it("stops calling once aborted, and answers null", async () => {
    const controller = new AbortController();
    const file = fileOf(30);
    const call = vi.fn<PdfCall>((_h, args) => {
      if (args.offset === 10) controller.abort();
      return Promise.resolve({ data: b64(file.subarray(Number(args.offset), Number(args.offset) + 10)), size: 30 });
    });
    expect(await fetchPdf(call, "pdf", {}, { chunk: 10, signal: controller.signal })).toBeNull();
    expect(call).toHaveBeenCalledTimes(2);
    expect(await fetchPdf(call, "pdf", {}, { signal: controller.signal })).toBeNull();
    expect(call).toHaveBeenCalledTimes(2);
  });

  it("answers null for a failure that came after the abort", async () => {
    const controller = new AbortController();
    const call = vi.fn<PdfCall>(() => { controller.abort(); return Promise.reject(new Error("gone")); });
    expect(await fetchPdf(call, "pdf", {}, { signal: controller.signal })).toBeNull();
  });
});

describe("decodeInto", () => {
  it("writes the decoded bytes at their offset", () => {
    const out = new Uint8Array(6);
    decodeInto(btoa("\u0001\u0002ÿ"), out, 2);
    expect([...out]).toEqual([0, 0, 1, 2, 255, 0]);
  });
});

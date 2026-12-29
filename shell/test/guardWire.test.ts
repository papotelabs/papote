// The wire's encoder and decoder are the ones taken at boot (api/guard.ts): plugin page code that
// replaces `JSON.stringify` or `JSON.parse` later neither reads a request nor feeds an answer.

import { afterEach, describe, expect, it, vi } from "vitest";
import { nativeParse, nativeStringify } from "../src/api/guard";
import { parseIncoming } from "../src/api/incomingWire";
import { encodeRequest } from "../src/api/rpc";

afterEach(() => { vi.restoreAllMocks(); });

describe("the wire after JSON was replaced", () => {
  it("encodes a request without calling the replaced JSON.stringify", () => {
    const spy = vi.spyOn(JSON, "stringify").mockImplementation(() => "spied");
    const text = encodeRequest(7, "workspace.list", { a: 1 });
    expect(spy).not.toHaveBeenCalled();
    expect(JSON.parse(text)).toEqual({ jsonrpc: "2.0", id: 7, method: "workspace.list", params: { a: 1 } });
  });

  it("decodes a frame without calling the replaced JSON.parse", () => {
    const spy = vi.spyOn(JSON, "parse").mockImplementation(() => { throw new Error("replaced"); });
    const answer = parseIncoming('{"jsonrpc":"2.0","id":3,"result":{"ok":true}}');
    expect(spy).not.toHaveBeenCalled();
    expect(answer).not.toBeNull();
  });

  it("reads text that is not JSON as nothing, and the saved parser throws as JSON.parse does", () => {
    expect(parseIncoming("not json")).toBeNull();
    expect(() => nativeParse("{")).toThrow(SyntaxError);
    expect(nativeParse("[1,2]")).toEqual([1, 2]);
    expect(nativeStringify({ b: [1] })).toBe('{"b":[1]}');
  });
});

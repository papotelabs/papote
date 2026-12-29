// @vitest-environment jsdom
// The socket guard keeps the browser's own `send` and calls it without `Function.prototype.call`,
// which code that runs later can replace (api/guard.ts).

import { afterEach, describe, expect, it, vi } from "vitest";

// eslint-disable-next-line @typescript-eslint/unbound-method -- put back as it was after each test.
const originalCall = Function.prototype.call;
afterEach(() => {
  Function.prototype.call = originalCall;
  vi.resetModules();
});

describe("nativeSend", () => {
  it("still reaches the send taken at boot when Function.prototype.call is replaced", async () => {
    const send = vi.fn();
    const close = vi.fn();
    vi.spyOn(WebSocket.prototype, "send").mockImplementation(send);
    vi.spyOn(WebSocket.prototype, "close").mockImplementation(close);
    vi.resetModules();
    const { nativeSend, nativeClose } = await import("../src/api/guard");
    const hijacked = vi.fn();
    Function.prototype.call = function replaced() {
      hijacked();
      return undefined;
    };
    const socket = {} as WebSocket;
    nativeSend(socket, "frame");
    nativeClose(socket, 1000, "bye");
    Function.prototype.call = originalCall;
    expect(hijacked).not.toHaveBeenCalled();
    expect(send).toHaveBeenCalledWith("frame");
    expect(close).toHaveBeenCalledWith(1000, "bye");
  });
});

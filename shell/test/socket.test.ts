// The connection's socket (api/socket.ts): the browser's WebSocket behind the small interface, opened,
// sent to and closed with the functions guard.ts took at boot, so page code that replaces them later
// neither sees the token nor the requests.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

class FakeWebSocket {
  static instances: FakeWebSocket[] = [];
  sent: string[] = [];
  closed: [number | undefined, string | undefined][] = [];
  onopen: ((event: unknown) => void) | null = null;
  onmessage: ((event: MessageEvent<unknown>) => void) | null = null;
  onclose: ((event: CloseEvent) => void) | null = null;
  onerror: ((event: unknown) => void) | null = null;
  constructor(readonly url: string, readonly protocols: string[]) {
    FakeWebSocket.instances.push(this);
  }
  send(data: string): void {
    this.sent.push(data);
  }
  close(code?: number, reason?: string): void {
    this.closed.push([code, reason]);
  }
}

/** The socket module, evaluated after the fake took the place of the browser's `WebSocket`, as at boot. */
async function boot() {
  vi.resetModules();
  vi.stubGlobal("WebSocket", FakeWebSocket);
  return import("../src/api/socket");
}

beforeEach(() => {
  FakeWebSocket.instances = [];
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("openWebSocket", () => {
  it("opens the native socket with the address and both subprotocols, and passes its events on", async () => {
    const { openWebSocket } = await boot();
    const socket = openWebSocket("wss://papote.example.com", ["papote.v1", "token.abc"]);
    const native = FakeWebSocket.instances[0];
    expect(native?.url).toBe("wss://papote.example.com");
    expect(native?.protocols).toEqual(["papote.v1", "token.abc"]);

    const seen: string[] = [];
    socket.onopen = () => { seen.push("open"); };
    socket.onmessage = (event) => { seen.push(`message:${String(event.data)}`); };
    socket.onclose = (event) => { seen.push(`close:${String(event.code)}:${event.reason}`); };
    socket.onerror = () => { seen.push("error"); };
    native?.onopen?.({});
    native?.onmessage?.({ data: "hello" } as MessageEvent<unknown>);
    native?.onerror?.({});
    native?.onclose?.({ code: 1006, reason: "gone" } as CloseEvent);
    expect(seen).toEqual(["open", "message:hello", "error", "close:1006:gone"]);
  });

  it("drops an event no one listens to, without throwing", async () => {
    const { openWebSocket } = await boot();
    openWebSocket("ws://127.0.0.1:1", ["papote.v1"]);
    const native = FakeWebSocket.instances[0];
    expect(() => {
      native?.onopen?.({});
      native?.onmessage?.({ data: "x" } as MessageEvent<unknown>);
      native?.onerror?.({});
      native?.onclose?.({ code: 1000, reason: "" } as CloseEvent);
    }).not.toThrow();
  });

  it("sends and closes with the functions taken at boot, not the ones page code put in their place", async () => {
    const { openWebSocket } = await boot();
    const socket = openWebSocket("ws://127.0.0.1:1", ["papote.v1"]);
    const native = FakeWebSocket.instances[0];
    const spy = vi.fn();
    const original = { send: Object.getOwnPropertyDescriptor(FakeWebSocket.prototype, "send"), close: Object.getOwnPropertyDescriptor(FakeWebSocket.prototype, "close") };
    try {
      // Page code of a power plugin, running after boot.
      FakeWebSocket.prototype.send = spy;
      FakeWebSocket.prototype.close = spy;
      vi.stubGlobal("WebSocket", function Other() { /* a constructor that opens nothing */ });
      socket.send('{"token":"secret"}');
      socket.close(1000, "bye");
    } finally {
      if (original.send) Object.defineProperty(FakeWebSocket.prototype, "send", original.send);
      if (original.close) Object.defineProperty(FakeWebSocket.prototype, "close", original.close);
    }
    expect(spy).not.toHaveBeenCalled();
    expect(native?.sent).toEqual(['{"token":"secret"}']);
    expect(native?.closed).toEqual([[1000, "bye"]]);
  });

  it("forwards a send and a close to the socket", async () => {
    const { openWebSocket } = await boot();
    const socket = openWebSocket("ws://127.0.0.1:1", ["papote.v1"]);
    socket.send("one");
    socket.close(1000, "done");
    socket.close();
    const native = FakeWebSocket.instances[0];
    expect(native?.sent).toEqual(["one"]);
    expect(native?.closed).toEqual([[1000, "done"], [undefined, undefined]]);
  });
});

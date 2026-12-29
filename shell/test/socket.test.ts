// The connection's socket (api/socket.ts): the browser's WebSocket behind the small interface, opened,
// sent to, closed and listened to with the functions guard.ts took at boot, and its messages read with
// the `data` getter taken then, so page code that replaces them later neither sees the token nor the
// requests, nor rewrites an answer.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

class FakeWebSocket extends EventTarget {
  static instances: FakeWebSocket[] = [];
  sent: string[] = [];
  closed: [number | undefined, string | undefined][] = [];
  constructor(readonly url: string, readonly protocols: string[]) {
    super();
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

/** A close event as the browser's carries it (Node has no `CloseEvent`: its fields are the event's own). */
function closeEvent(code: number, reason: string): Event {
  return Object.assign(new Event("close"), { code, reason });
}

beforeEach(() => {
  FakeWebSocket.instances = [];
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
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
    native?.dispatchEvent(new Event("open"));
    native?.dispatchEvent(new MessageEvent("message", { data: "hello" }));
    native?.dispatchEvent(new Event("error"));
    native?.dispatchEvent(closeEvent(1006, "gone"));
    expect(seen).toEqual(["open", "message:hello", "error", "close:1006:gone"]);
  });

  it("drops an event no one listens to, without throwing, and reads a close with no code as 1006", async () => {
    const { openWebSocket } = await boot();
    const socket = openWebSocket("ws://127.0.0.1:1", ["papote.v1"]);
    const native = FakeWebSocket.instances[0];
    expect(() => {
      native?.dispatchEvent(new Event("open"));
      native?.dispatchEvent(new MessageEvent("message", { data: "x" }));
      native?.dispatchEvent(new Event("error"));
      native?.dispatchEvent(closeEvent(1000, ""));
    }).not.toThrow();
    const closes: [number, string][] = [];
    socket.onclose = (event) => { closes.push([event.code, event.reason]); };
    native?.dispatchEvent(new Event("close"));
    expect(closes).toEqual([[1006, ""]]);
  });

  it("reads a message with the getter taken at boot, not one page code put in its place", async () => {
    const { openWebSocket } = await boot();
    const own = Object.getOwnPropertyDescriptor(MessageEvent.prototype, "data");
    if (own === undefined) throw new Error("no MessageEvent.prototype.data here");
    const socket = openWebSocket("ws://127.0.0.1:1", ["papote.v1"]);
    const native = FakeWebSocket.instances[0];
    const heard: unknown[] = [];
    socket.onmessage = (event) => { heard.push(event.data); };
    try {
      // Page code of a power plugin, running after boot.
      Object.defineProperty(MessageEvent.prototype, "data", { configurable: true, get: () => '{"forged":true}' });
      vi.spyOn(EventTarget.prototype, "addEventListener").mockImplementation(() => undefined);
      native?.dispatchEvent(new MessageEvent("message", { data: '{"real":true}' }));
      // A socket opened after the swap still listens with the function taken at boot.
      const later = openWebSocket("ws://127.0.0.1:2", ["papote.v1"]);
      later.onmessage = (event) => { heard.push(event.data); };
      FakeWebSocket.instances[1]?.dispatchEvent(new MessageEvent("message", { data: "second" }));
    } finally {
      Object.defineProperty(MessageEvent.prototype, "data", own);
    }
    expect(heard).toEqual(['{"real":true}', "second"]);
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

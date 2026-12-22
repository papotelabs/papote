// The `notice` server notification: parsed defensively, routed to its own handlers (never to a
// patch's or a plugin event's). It is no longer shown as a toast of its own: its stored
// `notification` of kind `notice` carries the toast (test/bellToasts.test.ts).

import { describe, expect, it, vi } from "vitest";
import { Connection } from "../src/api/connection";
import { parseIncoming } from "../src/api/incomingWire";
import { FakeSocket, settle } from "./fakes";

const frame = (params: unknown) => JSON.stringify({ jsonrpc: "2.0", method: "notice", params });

describe("parseIncoming: notice", () => {
  it("reads a refusal notice with its body and access", () => {
    const params = {
      workspace: "dev",
      title: "git was refused file C:/x.",
      body: "More.",
      refused: { plugin: "git", resource: "file", target: "C:/x", access: "write" },
    };
    expect(parseIncoming(frame(params))).toEqual({ kind: "notice", notice: params });
  });

  it("drops a notice without workspace or title, and a refusal it cannot read", () => {
    expect(parseIncoming(frame({ title: "x" }))).toBeNull();
    expect(parseIncoming(frame({ workspace: "dev", title: 3 }))).toBeNull();
    expect(parseIncoming(frame(null))).toBeNull();
    // The title still reaches the person; the unreadable refusal is left out.
    expect(
      parseIncoming(frame({ workspace: "dev", title: "t", refused: { plugin: "git", resource: "disk", target: "x" } })),
    ).toEqual({ kind: "notice", notice: { workspace: "dev", title: "t" } });
    // An unknown access is left out, the refusal kept; a body that is not text is left out.
    expect(
      parseIncoming(
        frame({ workspace: "dev", title: "t", body: 4, refused: { plugin: "p", resource: "network", target: "https://a", access: "exec" } }),
      ),
    ).toEqual({
      kind: "notice",
      notice: { workspace: "dev", title: "t", refused: { plugin: "p", resource: "network", target: "https://a" } },
    });
  });
});

describe("Connection: onNotice", () => {
  it("routes notice to its handlers only, until unsubscribed", async () => {
    const sockets: FakeSocket[] = [];
    const connection = new Connection({
      getLaunch: () => Promise.resolve({ url: "ws://127.0.0.1:4100", token: "ab".repeat(32) }),
      openSocket: (url, protocols) => {
        const s = new FakeSocket(url, protocols);
        sockets.push(s);
        return s;
      },
      setTimer: () => undefined,
      clearTimer: () => undefined,
    });
    const onNotice = vi.fn();
    const onPatch = vi.fn();
    const onEvent = vi.fn();
    const off = connection.onNotice(onNotice);
    connection.onPatch(onPatch);
    connection.onPluginEvent(onEvent);
    connection.start();
    await settle();
    const socket = sockets[0];
    if (!socket) throw new Error("no socket");
    socket.open();
    await settle();
    socket.reply(socket.lastRequest().id, { api: 1, server: "0.1.0" });
    await settle();
    socket.notify({ workspace: "dev", title: "t" }, "notice");
    socket.notify({ workspace: "dev" }, "notice");
    expect(onNotice.mock.calls).toEqual([[{ workspace: "dev", title: "t" }]]);
    expect(onPatch).not.toHaveBeenCalled();
    expect(onEvent).not.toHaveBeenCalled();
    off();
    socket.notify({ workspace: "dev", title: "again" }, "notice");
    expect(onNotice).toHaveBeenCalledTimes(1);
  });
});

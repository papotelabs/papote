import { describe, expect, it } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { Topics } from "../src/api/topics";
import { STOP_RETRY_MS, canStop, stopTurn } from "../src/state/stop";
import { FakeTransport, settle } from "./fakes";

const busy = () => new RpcFailure({ code: codes.busy, message: "busy" });

describe("canStop", () => {
  it("shows Stop while working or waiting on a card, not on your turn", () => {
    expect(canStop("working")).toBe(true);
    expect(canStop("needs-you")).toBe(true);
    expect(canStop("your-turn")).toBe(false);
  });
});

describe("stopTurn", () => {
  it("answers the stopped run, or null when nothing ran", async () => {
    const asked: string[] = [];
    const result = await stopTurn("c_1", {
      request: (id) => { asked.push(id); return Promise.resolve({ stopped: "r_1" }); },
    });
    expect(result).toEqual({ stopped: "r_1" });
    expect(asked).toEqual(["c_1"]);
    expect(await stopTurn("c_1", { request: () => Promise.resolve({ stopped: null }) })).toEqual({ stopped: null });
  });

  it("retries after a short delay while the backend is busy", async () => {
    const waits: number[] = [];
    let calls = 0;
    const result = await stopTurn("c_1", {
      request: () => (++calls < 3 ? Promise.reject(busy()) : Promise.resolve({ stopped: "r_2" })),
      wait: (ms) => { waits.push(ms); return Promise.resolve(); },
    });
    expect(result).toEqual({ stopped: "r_2" });
    expect(waits).toEqual(STOP_RETRY_MS.slice(0, 2));
  });

  it("gives up with busy after its retries, and never retries other errors", async () => {
    let calls = 0;
    await expect(stopTurn("c_1", {
      request: () => { calls++; return Promise.reject(busy()); },
      wait: () => Promise.resolve(),
    })).rejects.toMatchObject({ code: codes.busy });
    expect(calls).toBe(STOP_RETRY_MS.length + 1);

    calls = 0;
    await expect(stopTurn("c_x", {
      request: () => { calls++; return Promise.reject(new RpcFailure({ code: codes.notFound, message: "no such conversation" })); },
      wait: () => Promise.resolve(),
    })).rejects.toMatchObject({ code: codes.notFound });
    expect(calls).toBe(1);
  });
});

interface Snap {
  conversation: { state: string };
  messages: Record<string, { id: string; status: string; blocks: { type: string; text: string }[] }>;
  cards: Record<string, { id: string; status: string | null }>;
}

describe("a stop's patches", () => {
  it("leave the message stopped and empty, the card expired, and the conversation your turn", async () => {
    const T = "conversation/c_1";
    const transport = new FakeTransport();
    const frames: (() => void)[] = [];
    const topics = new Topics(transport, (fn) => frames.push(fn));
    const handle = topics.acquire<Snap>(T);
    const snapshot: Snap = {
      conversation: { state: "working" },
      messages: { m_1: { id: "m_1", status: "streaming", blocks: [{ type: "text", text: "Half a sen" }] } },
      cards: { k_1: { id: "k_1", status: "pending" } },
    };
    transport.of("sub")[0]?.resolve({ topic: T, seq: 1, snapshot });
    await settle();
    expect(canStop(handle.state.data?.conversation.state as "working")).toBe(true);

    transport.push({ topic: T, seq: 2, ops: [{ op: "set", path: ["messages", "m_1", "status"], value: "stopped" }] });
    transport.push({ topic: T, seq: 3, ops: [{ op: "set", path: ["messages", "m_1", "blocks"], value: [] }] });
    transport.push({ topic: T, seq: 4, ops: [{ op: "set", path: ["cards", "k_1", "status"], value: "expired" }] });
    transport.push({ topic: T, seq: 5, ops: [{ op: "set", path: ["conversation", "state"], value: "your-turn" }] });
    for (const fn of frames.splice(0)) fn();

    const data = handle.state.data;
    expect(data?.messages.m_1).toMatchObject({ status: "stopped", blocks: [] });
    expect(data?.cards.k_1?.status).toBe("expired");
    expect(data?.conversation.state).toBe("your-turn");
    expect(canStop("your-turn")).toBe(false);
    expect(transport.of("sub")).toHaveLength(1); // no gap, no resubscribe
  });
});

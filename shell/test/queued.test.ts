import type { Block } from "@bindings/Block";
import type { Message } from "@bindings/Message";
import type { MessageStatus } from "@bindings/MessageStatus";
import { describe, expect, it } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { Topics } from "../src/api/topics";
import { timeline } from "../src/state/format";
import type { RestoredFile } from "../src/state/draftFiles";
import type { RestoredImage } from "../src/state/draftImages";
import {
  draftWithTakenBack,
  leftWaiting,
  presentMessages,
  queuedOf,
  recordedIds,
  sendMode,
  takeBack,
  unqueueErrorText,
  type MessageSlot,
  type TakeBackPorts,
} from "../src/state/queued";
import { FakeTransport, settle } from "./fakes";

function msg(id: string, status: MessageStatus, blocks: Block[] = [{ type: "text", text: id }], role: Message["role"] = "user"): Message {
  return { id, conversationId: "c_1", turnId: "r_1", role, status, createdAt: 0, blocks };
}

const image = (attachment: string): Block => ({ type: "image", attachment, mime: "image/png", width: 10, height: 5, size: 40 });

describe("which messages the timeline draws, and which wait in the queue", () => {
  const messages: Record<string, MessageSlot> = {
    m_01A: msg("m_01A", "complete"),
    m_01D: msg("m_01D", "queued"),
    m_01B: msg("m_01B", "queued"),
    m_01C: msg("m_01C", "streaming", [], "assistant"),
    m_01E: null,
  };

  it("leaves queued and gone messages out of the timeline", () => {
    expect(recordedIds(messages).sort()).toEqual(["m_01A", "m_01C"]);
  });

  it("lists the queued ones oldest first, whatever the map's order", () => {
    expect(queuedOf(messages).map((m) => m.id)).toEqual(["m_01B", "m_01D"]);
  });

  it("reads every present message, never a null", () => {
    expect(presentMessages(messages).map((m) => m.id).sort()).toEqual(["m_01A", "m_01B", "m_01C", "m_01D"]);
  });
});

describe("what Send does", () => {
  it("starts a turn on the person's turn, queues while a turn runs or waits on a card, nothing once ended", () => {
    expect(sendMode("your-turn")).toBe("send");
    expect(sendMode("done")).toBe("send");
    expect(sendMode("working")).toBe("queue");
    expect(sendMode("needs-you")).toBe("queue");
    expect(sendMode("ended")).toBeNull();
  });

  it("offers Send for queued messages only when they were left on the person's turn", () => {
    const one = [msg("m_1", "queued")];
    expect(leftWaiting("your-turn", one)).toBe(true);
    expect(leftWaiting("done", one)).toBe(true);
    expect(leftWaiting("working", one)).toBe(false);
    expect(leftWaiting("needs-you", one)).toBe(false);
    expect(leftWaiting("your-turn", [])).toBe(false);
  });
});

describe("the composer after a Cancel", () => {
  it("puts the message's text before what was typed since", () => {
    expect(draftWithTakenBack("", "fix the test")).toBe("fix the test");
    expect(draftWithTakenBack("  ", "fix the test")).toBe("fix the test");
    expect(draftWithTakenBack("and the docs", "fix the test")).toBe("fix the test\n\nand the docs");
    expect(draftWithTakenBack("as typed", "")).toBe("as typed");
  });
});

function ports(options: { refuse?: Error; draft?: string } = {}) {
  const drafts = new Map<string, string>([["c_1", options.draft ?? ""]]);
  const restored: RestoredImage[] = [];
  const restoredFiles: RestoredFile[] = [];
  const shown: [string, string][] = [];
  const asked: [string, string][] = [];
  const p: TakeBackPorts = {
    unqueue: (conversation, message) => {
      asked.push([conversation, message]);
      return options.refuse === undefined ? Promise.resolve() : Promise.reject(options.refuse);
    },
    draftOf: (c) => drafts.get(c) ?? "",
    setDraft: (c, t) => { drafts.set(c, t); },
    restoreImages: (_c, images) => { restored.push(...images); return images.map((_, i) => `k${i}`); },
    restoreFiles: (_c, files) => { restoredFiles.push(...files); },
    imageSrc: (_c, attachment) => Promise.resolve(attachment === "a_gone" ? null : `data:${attachment}`),
    showImage: (_c, key, src) => { shown.push([key, src]); },
  };
  return { p, drafts, restored, restoredFiles, shown, asked };
}

describe("takeBack", () => {
  it("cancels the message, then brings its text and images back into the composer", async () => {
    const h = ports({ draft: "typed since" });
    const m = msg("m_q", "queued", [image("a_1"), image("a_gone"), { type: "text", text: "look at these" }]);
    await takeBack(m, h.p);
    expect(h.asked).toEqual([["c_1", "m_q"]]);
    expect(h.drafts.get("c_1")).toBe("look at these\n\ntyped since");
    expect(h.restored.map((i) => i.attachment)).toEqual(["a_1", "a_gone"]);
    // An image whose bytes cannot be read keeps its blank tile; it still goes with Send.
    expect(h.shown).toEqual([["k0", "data:a_1"]]);
    expect(h.restoredFiles).toEqual([]);
  });

  it("brings the message's files back as ready chips, in order", async () => {
    const h = ports();
    const file = (attachment: string, name: string): Block => ({ type: "file", attachment, name, path: `.papote/attachments/c_1/${name}`, size: 12 });
    await takeBack(msg("m_q", "queued", [image("a_1"), file("a_2", "notes.txt"), file("a_3", "data.csv"), { type: "text", text: "see" }]), h.p);
    expect(h.restored.map((i) => i.attachment)).toEqual(["a_1"]);
    expect(h.restoredFiles).toEqual([
      { attachment: "a_2", name: "notes.txt", path: ".papote/attachments/c_1/notes.txt", size: 12 },
      { attachment: "a_3", name: "data.csv", path: ".papote/attachments/c_1/data.csv", size: 12 },
    ]);
  });

  it("leaves the composer as it was when the agent already has the message", async () => {
    const refusal = new RpcFailure({ code: codes.conflict, message: "message m_q was already sent to the agent" });
    const h = ports({ refuse: refusal, draft: "typed" });
    await expect(takeBack(msg("m_q", "queued", [image("a_1")]), h.p)).rejects.toBe(refusal);
    expect(h.drafts.get("c_1")).toBe("typed");
    expect(h.restored).toEqual([]);
  });
});

describe("unqueueErrorText", () => {
  it("says plainly that a message already handed over cannot be cancelled, without its id", () => {
    const text = unqueueErrorText(new RpcFailure({ code: codes.conflict, message: "message m_q was already read" }), "Claude", () => "x");
    expect(text).toContain("Claude already has this message");
    expect(text).not.toContain("m_q");
  });

  it("says any other failure in the caller's words", () => {
    expect(unqueueErrorText(new Error("socket closed"), "Claude", (e) => (e as Error).message)).toBe(
      "The message could not be cancelled: socket closed",
    );
  });
});

interface Snap {
  conversation: { state: string };
  messages: Record<string, MessageSlot>;
  cards: Record<string, unknown>;
}

describe("a queued message read by the model", () => {
  it("leaves the queue and shows once, at its new place, in the same frame", async () => {
    const T = "conversation/c_1";
    const transport = new FakeTransport();
    const frames: (() => void)[] = [];
    const topics = new Topics(transport, (fn) => frames.push(fn));
    const handle = topics.acquire<Snap>(T);
    transport.of("sub")[0]?.resolve({
      topic: T,
      seq: 1,
      snapshot: {
        conversation: { state: "working" },
        messages: { m_01A: msg("m_01A", "complete"), m_01B: msg("m_01B", "complete", [], "assistant"), m_01C: msg("m_01C", "queued") },
        cards: {},
      },
    });
    await settle();
    const drawn = () => {
      const messages = handle.state.data?.messages ?? {};
      return { timeline: timeline(recordedIds(messages), []), queued: queuedOf(messages).map((m) => m.id) };
    };
    expect(drawn()).toEqual({ timeline: ["m:m_01A", "m:m_01B"], queued: ["m_01C"] });

    // As the engine publishes a reading: the queued id leaves, then its read copy comes under a new id.
    transport.push({ topic: T, seq: 2, ops: [{ op: "set", path: ["messages", "m_01C"], value: null }] });
    transport.push({ topic: T, seq: 3, ops: [{ op: "set", path: ["messages", "m_01D"], value: msg("m_01D", "complete", [{ type: "text", text: "m_01C" }]) }] });
    expect(frames).toHaveLength(1); // both wait for one frame: never drawn apart
    for (const fn of frames.splice(0)) fn();

    expect(drawn()).toEqual({ timeline: ["m:m_01A", "m:m_01B", "m:m_01D"], queued: [] });
    expect(transport.of("sub")).toHaveLength(1); // no gap, no resubscribe
  });

  it("taken back, leaves without a trace", async () => {
    const T = "conversation/c_2";
    const transport = new FakeTransport();
    const frames: (() => void)[] = [];
    const topics = new Topics(transport, (fn) => frames.push(fn));
    const handle = topics.acquire<Snap>(T);
    transport.of("sub")[0]?.resolve({
      topic: T,
      seq: 1,
      snapshot: { conversation: { state: "working" }, messages: { m_01A: msg("m_01A", "queued") }, cards: {} },
    });
    await settle();
    transport.push({ topic: T, seq: 2, ops: [{ op: "set", path: ["messages", "m_01A"], value: null }] });
    for (const fn of frames.splice(0)) fn();
    const messages = handle.state.data?.messages ?? {};
    expect(queuedOf(messages)).toEqual([]);
    expect(recordedIds(messages)).toEqual([]);
    expect(presentMessages(messages)).toEqual([]);
  });
});

// The live turn's place and state (state/turn.ts): which message heads each turn, where the one
// moving mark is (a wait line, a running tool's row, the name line) and when it shows an error.

import type { Block } from "@bindings/Block";
import { describe, expect, it } from "vitest";
import type { Turn } from "@bindings/Turn";
import { IDLE, doneLines, lastTurn, liveTurn, turnDuration, turnHeads, waitOf, type TurnMessage } from "../src/state/turn";
import { elapsedText, messageCountText, tt } from "../src/state/turnStrings";

function msg(id: string, turnId: string, role: string, status = "complete", blocks: Block[] = [], createdAt = 1000): TurnMessage {
  return { id, turnId, role, status, createdAt, blocks };
}
const text = (t: string): Block => ({ type: "text", text: t });
const call = (id: string): Block => ({ type: "toolCall", id, name: "files.read", input: {} });
const thinking: Block = { type: "thinking", text: "hmm" };
const none = () => false;
const live = (turn: TurnMessage[], o: Partial<{ working: boolean; failed: boolean; hasResult: (c: string) => boolean; startedAt: number; heads: Set<string>; completed: boolean }> = {}) =>
  liveTurn(turn, { working: o.working ?? true, failed: o.failed ?? false, hasResult: o.hasResult ?? none, startedAt: o.startedAt ?? null, completed: o.completed ?? false, ...(o.heads ? { heads: o.heads } : {}) });

describe("turns", () => {
  const history = [
    msg("u1", "t1", "user"),
    msg("a1", "t1", "assistant", "complete", [call("c1")]),
    msg("r1", "t1", "tool"),
    msg("a2", "t1", "assistant", "complete", [text("ok")]),
    msg("u2", "t2", "user"),
    msg("a3", "t2", "assistant"),
  ];

  it("takes the messages of the last turn", () => {
    expect(lastTurn(history).map((m) => m.id)).toEqual(["u2", "a3"]);
    expect(lastTurn([])).toEqual([]);
  });

  it("heads each turn with its first reply", () => {
    expect([...turnHeads(history)]).toEqual(["a1", "a3"]);
  });
});

describe("the live turn", () => {
  const user = msg("u", "t", "user", "complete", [text("hi")], 500);

  it("is idle with nothing, or when the conversation is not working", () => {
    expect(live([])).toEqual(IDLE);
    expect(live([user, msg("a", "t", "assistant", "complete", [text("ok")])], { working: false })).toEqual(IDLE);
  });

  it("waits after the person's message before the reply has one, from when they sent it", () => {
    expect(live([user])).toEqual({ kind: "thinking", turn: "t", at: null, head: true, since: 500 });
  });

  it("counts the wait that opens the turn from the turn's start when its record says it", () => {
    expect(live([user], { startedAt: 450 })).toMatchObject({ kind: "thinking", at: null, since: 450 });
    const reply = msg("a", "t", "assistant", "streaming", [], 800);
    expect(live([user, reply], { startedAt: 450 })).toMatchObject({ kind: "thinking", at: "a", head: true, since: 450 });
  });

  it("thinks on the name line of a reply with no words yet, thinking blocks included", () => {
    const reply = msg("a", "t", "assistant", "streaming", [], 800);
    expect(live([user, reply])).toEqual({ kind: "thinking", turn: "t", at: "a", head: true, since: 500 });
    const reasoning = msg("a", "t", "assistant", "streaming", [thinking], 800);
    expect(live([user, reasoning])).toMatchObject({ kind: "thinking", at: "a", head: true });
  });

  it("writes once text streams, the mark on the turn's first reply", () => {
    const first = msg("a1", "t", "assistant", "complete", [call("c1")]);
    const second = msg("a2", "t", "assistant", "streaming", [text("Here")]);
    expect(live([user, first, msg("r", "t", "tool"), second], { hasResult: (c) => c === "c1" })).toEqual({ kind: "writing", turn: "t", head: "a1" });
  });

  it("puts the mark in the first call still without its result", () => {
    const reply = msg("a", "t", "assistant", "complete", [text("Let me look"), call("c1"), call("c2")]);
    expect(live([user, reply])).toEqual({ kind: "tool", turn: "t", call: "c1" });
    expect(live([user, reply], { hasResult: (c) => c === "c1" })).toEqual({ kind: "tool", turn: "t", call: "c2" });
  });

  it("shows a call the model is still writing as running", () => {
    const reply = msg("a", "t", "assistant", "streaming", [text("Reading"), call("c1")]);
    expect(live([user, reply])).toEqual({ kind: "tool", turn: "t", call: "c1" });
  });

  it("waits at a reply's end once every call is answered, from the last result", () => {
    const reply = msg("a", "t", "assistant", "complete", [call("c1"), call("c2")]);
    const results = [msg("r1", "t", "tool", "complete", [], 1500), msg("r2", "t", "tool", "complete", [], 1700)];
    expect(live([user, reply, ...results], { hasResult: () => true })).toEqual({ kind: "thinking", turn: "t", at: "a", head: false, since: 1700 });
    // No result message to time it by: the view counts from when it saw the wait.
    expect(live([user, msg("a", "t", "assistant", "complete", [text("ok")])])).toMatchObject({ kind: "thinking", at: "a", since: null });
  });

  it("thinks on a wait line after the tools when a later reply has no words yet", () => {
    const first = msg("a1", "t", "assistant", "complete", [call("c1")]);
    const second = msg("a2", "t", "assistant", "streaming", [], 2000);
    expect(live([user, first, msg("r", "t", "tool"), second], { hasResult: () => true })).toEqual({ kind: "thinking", turn: "t", at: "a2", head: false, since: 2000 });
  });

  it("fails on a turn-failed card or an interrupted reply, working or not", () => {
    const reply = msg("a", "t", "assistant", "complete", [text("x")]);
    expect(live([user, reply], { failed: true, working: false })).toEqual({ kind: "error", turn: "t", head: "a" });
    expect(live([user, msg("a", "t", "assistant", "interrupted")])).toEqual({ kind: "error", turn: "t", head: "a" });
    expect(live([user], { failed: true })).toEqual({ kind: "error", turn: "t", head: null });
  });

  it("marks no error on a turn that went on after its failure and completed", () => {
    const turn = [user, msg("a", "t", "assistant", "interrupted"), msg("b", "t", "assistant")];
    expect(live(turn, { failed: true, working: false }).kind).toBe("error");
    expect(live(turn, { failed: true, working: false, completed: true })).toBe(IDLE);
  });

  it("writes and fails on the latest name line after a handoff, beside the agent writing now", () => {
    const first = msg("a1", "t", "assistant", "complete", [call("c1")]);
    const second = msg("a2", "t", "assistant", "streaming", [text("Here")]);
    const turn = [user, first, msg("r", "t", "tool"), second];
    const handed = new Set(["a1", "a2"]);
    expect(live(turn, { hasResult: () => true, heads: handed })).toEqual({ kind: "writing", turn: "t", head: "a2" });
    expect(live(turn, { failed: true, heads: handed })).toEqual({ kind: "error", turn: "t", head: "a2" });
    // One author all along: the turn's one name line keeps the mark.
    expect(live(turn, { hasResult: () => true, heads: new Set(["a1"]) })).toEqual({ kind: "writing", turn: "t", head: "a1" });
  });
});

describe("a turn that waits for a free process place", () => {
  const user = msg("u", "t", "user", "complete", [text("hi")], 500);
  const placed = (turn: TurnMessage[], o: Partial<{ working: boolean; failed: boolean; hasResult: (c: string) => boolean; placeSince: number | null }> = {}) =>
    liveTurn(turn, { working: o.working ?? true, failed: o.failed ?? false, hasResult: o.hasResult ?? none, startedAt: 450, placeSince: o.placeSince === undefined ? 9000 : o.placeSince });

  it("says so after the person's message for the wait that opens the turn, from when that wait began", () => {
    expect(placed([user])).toEqual({ kind: "place", turn: "t", at: null, head: true, since: 9000 });
  });

  it("says so at the last reply's end in the middle of a turn, after a tool result", () => {
    const reply = msg("a", "t", "assistant", "complete", [call("c1")]);
    const result = msg("r1", "t", "tool", "complete", [], 1500);
    expect(placed([user, reply, result], { hasResult: () => true })).toEqual({ kind: "place", turn: "t", at: "a", head: false, since: 9000 });
  });

  it("shows no tool as running after a card's answer whose call has no result yet", () => {
    const reply = msg("a", "t", "assistant", "complete", [text("One question"), call("ask")]);
    expect(placed([user, reply])).toMatchObject({ kind: "place", at: "a", head: false });
  });

  it("is back to thinking as soon as the wait for a place is over", () => {
    expect(placed([user], { placeSince: null })).toEqual({ kind: "thinking", turn: "t", at: null, head: true, since: 450 });
    expect(live([user])).toMatchObject({ kind: "thinking" });
  });

  it("leaves a failed turn and one that is not working as they are", () => {
    const reply = msg("a", "t", "assistant", "complete", [text("x")]);
    expect(placed([user, reply], { failed: true })).toEqual({ kind: "error", turn: "t", head: "a" });
    expect(placed([user, msg("a", "t", "assistant", "interrupted")])).toEqual({ kind: "error", turn: "t", head: "a" });
    expect(placed([user, reply], { working: false })).toEqual(IDLE);
    expect(placed([])).toEqual(IDLE);
  });

  it("is a wait, as thinking is; a tool, writing, an error and idle are not", () => {
    const place = placed([user]);
    expect(waitOf(place)).toBe(place);
    const thinks = live([user]);
    expect(waitOf(thinks)).toBe(thinks);
    expect(waitOf(IDLE)).toBeNull();
    expect(waitOf({ kind: "tool", turn: "t", call: "c" })).toBeNull();
    expect(waitOf({ kind: "writing", turn: "t", head: "a" })).toBeNull();
    expect(waitOf({ kind: "error", turn: "t", head: null })).toBeNull();
  });

  it("is worded as a wait for a place, with why and where, naming no single provider", () => {
    expect(tt("place", { elapsed: elapsedText(720_000, "en-US") })).toBe("Waiting for a free place · 12 min");
    expect(tt("place.why")).toContain("limit on agent processes running at once is reached");
    expect(`${tt("place.why")} ${tt("place.link")}`).not.toMatch(/Claude|Codex|Gemini|thinking/i);
    expect(tt("place.link")).toContain("Settings › Workspace › Limits");
  });
});

const record = (status: Turn["status"], startedAt: number, endedAt?: number) => ({
  status, startedAt, ...(endedAt === undefined ? {} : { endedAt }),
});

describe("a turn's time", () => {
  it("is its end less its start, once it completed", () => {
    expect(turnDuration(record("completed", 1000, 42_000))).toBe(41_000);
    expect(turnDuration(record("running", 1000))).toBeNull();
    expect(turnDuration(record("waiting", 1000))).toBeNull();
    expect(turnDuration(record("stopped", 1000, 5000))).toBeNull();
    expect(turnDuration(undefined)).toBeNull();
    expect(turnDuration(record("completed", 5000, 4000))).toBe(0);
  });

  const history = [
    msg("u1", "t1", "user"),
    msg("a1", "t1", "assistant", "complete", [call("c1")]),
    msg("r1", "t1", "tool"),
    msg("a2", "t1", "assistant", "complete", [text("ok")]),
    msg("u2", "t2", "user"),
    msg("a3", "t2", "assistant", "complete", [text("done")]),
  ];

  it("says it on every turn's name line, the last turn's marked as last", () => {
    const lines = doneLines(history, { t1: record("completed", 0, 41_000), t2: record("completed", 50_000, 102_000) });
    expect([...lines]).toEqual([["a1", { ms: 41_000, last: false }], ["a3", { ms: 52_000, last: true }]]);
  });

  it("says nothing for a turn still going, stopped, without a record or without a reply", () => {
    expect(doneLines(history, { t1: record("stopped", 0, 4000), t2: record("running", 50_000) }).size).toBe(0);
    expect(doneLines(history, {}).size).toBe(0);
    expect(doneLines([msg("u", "t", "user")], { t: record("completed", 0, 10) }).size).toBe(0);
  });

  it("keeps the last turn's line where it is once a new turn starts, without the mark", () => {
    const lines = doneLines([...history, msg("u3", "t3", "user")], { t2: record("completed", 50_000, 102_000) });
    expect([...lines]).toEqual([["a3", { ms: 52_000, last: false }]]);
  });
});

describe("the turn's words", () => {
  it("count the messages in the locale's plural form", () => {
    expect(messageCountText(1)).toBe("1 message");
    expect(messageCountText(34)).toBe("34 messages");
  });

  it("fill their placeholders and count whole seconds", () => {
    expect(tt("thinking", { agent: "Cook", elapsed: elapsedText(3400, "en-US") })).toBe("Cook is thinking · 3 sec");
    expect(elapsedText(64_000, "en-US")).toBe("1 min 4 sec");
    expect(elapsedText(-5, "en-US")).toBe("0 sec");
  });
});

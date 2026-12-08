// What the backend sends, read by api/rpc.ts, api/notificationWire.ts and api/sourcesWire.ts: frames
// whose method is an Object.prototype name, params of the wrong type, extra and `__proto__` fields,
// huge arrays and strings, and the same event twice. Every frame must read as something or as
// null; none may throw, return a function, or change Object.prototype.

import { afterEach, describe, expect, it } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { MALFORMED, installedChangedOf, noticeOf, parseIncoming } from "../src/api/incomingWire";
import { NOTIFICATION_KINDS, notificationOf, notificationsReadOf, notificationsSettledOf } from "../src/api/notificationWire";
import { MAX_TEXT } from "../src/api/errorData";
import { sourceRefusalOf } from "../src/api/sourcesWire";

const frame = (method: unknown, params: unknown): string => JSON.stringify({ jsonrpc: "2.0", method, params });
const proto = Object.prototype as unknown as Record<string, unknown>;

afterEach(() => {
  for (const key of ["polluted", "reason", "plugin", "count"]) Reflect.deleteProperty(proto, key);
});

describe("parseIncoming: methods that are Object.prototype names", () => {
  it("reads none of them as a notification", () => {
    for (const method of ["constructor", "__proto__", "toString", "hasOwnProperty", "valueOf", "isPrototypeOf", "__defineGetter__"]) {
      expect(parseIncoming(frame(method, {}))).toBeNull();
      expect(parseIncoming(frame(method, null))).toBeNull();
    }
  });

  it("reads a method that is not text as nothing, never throwing", () => {
    for (const method of [1, null, true, [], {}, ["patch"], { toString: "patch" }]) {
      expect(parseIncoming(frame(method, { topic: "t", seq: 1, ops: [] }))).toBeNull();
    }
    expect(parseIncoming(JSON.stringify({ params: {} }))).toBeNull();
  });
});

describe("parseIncoming: notifications with params of the wrong shape", () => {
  const methods = [
    "patch",
    "plugin.event",
    "link.changed",
    "plugin.reloaded",
    "plugin.installedChanged",
    "plugin.updatesChanged",
    "experimental.changed",
    "notice",
    "notification",
    "notifications.read",
    "notifications.settled",
  ];
  const wrong: unknown[] = [undefined, null, 0, -1, "", "x", true, [], [1, 2], { x: 1 }, { plugin: 5 }, { count: "3" }, { workspace: [], title: {} }];

  it("drops every method's wrong params as null", () => {
    for (const method of methods) {
      for (const params of wrong) {
        const text = params === undefined ? JSON.stringify({ method }) : frame(method, params);
        expect(parseIncoming(text), `${method} ${text}`).toBeNull();
      }
    }
  });

  it("takes plugin.sourcesChanged with any params, as it carries none", () => {
    for (const params of [undefined, null, 5, "x", [], { a: 1 }]) {
      expect(parseIncoming(JSON.stringify({ method: "plugin.sourcesChanged", params }))).toEqual({ kind: "plugin-sources-changed" });
    }
  });

  it("refuses a count that is not a whole number from zero", () => {
    for (const count of [-1, 1.5, "2", null, Number.POSITIVE_INFINITY, Number.NaN]) {
      expect(parseIncoming(frame("plugin.updatesChanged", { count }))).toBeNull();
    }
    expect(parseIncoming(frame("plugin.updatesChanged", { count: 0 }))).toEqual({ kind: "plugin-updates-changed", count: 0 });
    expect(parseIncoming(frame("plugin.updatesChanged", { count: 2 ** 40 }))).toEqual({ kind: "plugin-updates-changed", count: 2 ** 40 });
  });

  it("refuses an empty plugin id on plugin.reloaded and plugin.installedChanged", () => {
    expect(parseIncoming(frame("plugin.reloaded", { plugin: "" }))).toBeNull();
    expect(parseIncoming(frame("plugin.installedChanged", { plugin: "", change: "installed" }))).toBeNull();
    expect(parseIncoming(frame("plugin.installedChanged", { plugin: "a", change: "constructor" }))).toBeNull();
    expect(installedChangedOf({ plugin: "a", change: "undone", version: 5 })).toEqual({ plugin: "a", change: "undone", version: null });
  });

  it("keeps extra fields out of what it returns", () => {
    const read = parseIncoming(frame("plugin.reloaded", { plugin: "a", extra: "x", __proto__: { polluted: 1 } }));
    expect(read).toEqual({ kind: "plugin-reloaded", reloaded: { plugin: "a" } });
    expect(proto.polluted).toBeUndefined();
    const notice = noticeOf({ workspace: "w", title: "t", extra: 1, body: 5, refused: "x", programMissing: { plugin: 1 } });
    expect(notice).toEqual({ workspace: "w", title: "t" });
  });
});

describe("parseIncoming: answers", () => {
  it("settles an answer whose id is a number, whatever else it holds", () => {
    expect(parseIncoming('{"id":1,"result":null}')).toEqual({ kind: "response", id: 1, result: null });
    expect(parseIncoming('{"id":1,"error":5}')).toMatchObject({ kind: "error", id: 1, error: { message: MALFORMED } });
    expect(parseIncoming('{"id":1,"error":{"code":"x","message":"m"}}')).toMatchObject({ kind: "error", error: { code: codes.internal } });
    expect(parseIncoming('{"id":1}')).toMatchObject({ kind: "error", error: { code: codes.internal } });
    expect(parseIncoming('{"id":1,"result":1,"error":{"code":1,"message":"m"}}')).toMatchObject({ kind: "error", id: 1 });
  });

  it("ignores an id that is not a number: it settles nothing and is no notification", () => {
    for (const id of ["1", null, [], {}, true]) {
      expect(parseIncoming(JSON.stringify({ id, result: 1 }))).toBeNull();
    }
  });

  it("passes a result with a __proto__ key through as data, and pollutes nothing", () => {
    const read = parseIncoming('{"id":3,"result":{"__proto__":{"polluted":true},"constructor":{"prototype":{"polluted":true}}}}');
    expect(read).toMatchObject({ kind: "response", id: 3 });
    expect(proto.polluted).toBeUndefined();
    expect(({} as Record<string, unknown>).polluted).toBeUndefined();
  });

  it("reads a frame of a million characters, deep nesting and a huge array without throwing", () => {
    const big = "x".repeat(1_000_000);
    expect(parseIncoming(JSON.stringify({ id: 1, result: big }))).toMatchObject({ kind: "response" });
    const many = JSON.stringify({ id: 2, result: Array.from({ length: 200_000 }, (_, i) => i) });
    expect(parseIncoming(many)).toMatchObject({ kind: "response", id: 2 });
    expect(parseIncoming("[".repeat(100_000))).toBeNull();
    expect(parseIncoming(`{"id":1,"result":${"[".repeat(5000)}${"]".repeat(5000)}}`)).toMatchObject({ kind: "response" });
  });

  it("reads the same patch frame twice as the same patch twice: ordering is the topics' job", () => {
    const text = frame("patch", { topic: "workspace/dev", seq: 4, ops: [] });
    expect(parseIncoming(text)).toEqual(parseIncoming(text));
    expect(parseIncoming(text)).toMatchObject({ kind: "patch", notice: { seq: 4 } });
  });

  it("takes a patch whose ops are not valid ops (the topics check them), but not one without a list", () => {
    expect(parseIncoming(frame("patch", { topic: "t", seq: 1, ops: [null, 5, "x"] }))).toMatchObject({ kind: "patch" });
    expect(parseIncoming(frame("patch", { topic: "t", seq: 1, ops: {} }))).toBeNull();
    expect(parseIncoming(frame("patch", { topic: 5, seq: 1, ops: [] }))).toBeNull();
    expect(parseIncoming(frame("patch", { topic: "t", seq: "1", ops: [] }))).toBeNull();
  });
});

describe("notificationWire: values that are not what they seem", () => {
  const good = { id: "n_01", kind: "needs-you", title: "t", read: false, at: 1 };

  it("refuses a kind that is an Object.prototype name or not text", () => {
    for (const kind of ["constructor", "__proto__", "toString", 1, null, ["needs-you"], { toString: () => "needs-you" }]) {
      expect(notificationOf({ ...good, kind })).toBeNull();
    }
    for (const kind of NOTIFICATION_KINDS) expect(notificationOf({ ...good, kind })).not.toBeNull();
  });

  it("keeps a notice's missing program and locked store, so its toast offers Detect again or Unlock", () => {
    const programMissing = { plugin: "files", program: "rg", reason: "rg has no usable recorded path" };
    const n = notificationOf({ ...good, kind: "notice", programMissing, secretStoreLocked: true });
    expect(n?.programMissing).toEqual(programMissing);
    expect(n?.secretStoreLocked).toBe(true);
    const bad = notificationOf({ ...good, kind: "notice", programMissing: { plugin: 1, program: "rg", reason: "r" }, secretStoreLocked: "yes" });
    expect(bad?.programMissing).toBeUndefined();
    expect(bad?.secretStoreLocked).toBeUndefined();
  });

  it("refuses an entry whose id or title has the wrong type, and one that is not an object", () => {
    for (const bad of [null, 0, "n", [], [good], { ...good, id: 1 }, { ...good, title: null }, { ...good, read: "no" }]) {
      expect(notificationOf(bad)).toBeNull();
    }
  });

  it("reads read and settled lists with entries of the wrong type as null or without them", () => {
    for (const bad of [null, 1, "x", [], { ids: "n_1" }, { ids: [1] }, { ids: {} }]) {
      expect(notificationsReadOf(bad)).toBeNull();
    }
    expect(notificationsSettledOf({ conversation: 5, card: [] })).toBeNull();
    const ids = Array.from({ length: 100_000 }, (_, i) => `n_${i}`);
    expect(notificationsReadOf({ ids, unread: 1, needsYou: 0 })?.ids).toHaveLength(100_000);
    expect(notificationsReadOf({ ids: [1, "n_1", null, {}], unread: -5.5, needsYou: 2 })).toEqual({ ids: ["n_1"], unread: 0, needsYou: 2 });
    expect(notificationsReadOf({ ids, unread: Number.NaN, needsYou: 0 })).toBeNull();
  });
});

describe("sourceRefusalOf: a refusal that is not one", () => {
  const refusal = (data: unknown, code: number = codes.conflict) => new RpcFailure({ code, message: "m", data });

  it("reads each known reason with its one text field, and drops what else it holds", () => {
    expect(sourceRefusalOf(refusal({ reason: "unknown-source", id: "s", extra: 1 }))).toEqual({ reason: "unknown-source", id: "s" });
    expect(sourceRefusalOf(refusal({ reason: "name-reserved", name: "n" }))).toEqual({ reason: "name-reserved", name: "n" });
    expect(sourceRefusalOf(refusal({ reason: "bad-name", message: "m" }))).toEqual({ reason: "bad-name", message: "m" });
    expect(sourceRefusalOf(refusal({ reason: "badge-not-allowed", badge: "b" }))).toEqual({ reason: "badge-not-allowed", badge: "b" });
    expect(sourceRefusalOf(refusal({ reason: "root-changed", fingerprint: "f" }))).toEqual({ reason: "root-changed", fingerprint: "f" });
    expect(sourceRefusalOf(refusal({ reason: "duplicate", id: "d" }))).toEqual({ reason: "duplicate", id: "d" });
  });

  it("refuses a reason that is an Object.prototype name, not text, or unknown", () => {
    for (const reason of ["constructor", "__proto__", "toString", "hasOwnProperty", 1, null, ["bad-name"], "unknown", ""]) {
      expect(sourceRefusalOf(refusal({ reason, message: "m", id: "i", name: "n", badge: "b", fingerprint: "f" }))).toBeNull();
    }
    expect(proto.reason).toBeUndefined();
  });

  it("refuses a field of the wrong type, and an error that is not a conflict or not an RpcFailure", () => {
    expect(sourceRefusalOf(refusal({ reason: "bad-name", message: 5 }))).toBeNull();
    expect(sourceRefusalOf(refusal({ reason: "bad-name" }))).toBeNull();
    expect(sourceRefusalOf(refusal({ reason: "bad-name", message: "m" }, codes.internal))).toBeNull();
    for (const data of [null, undefined, 5, "bad-name", [], [{ reason: "bad-name", message: "m" }]]) expect(sourceRefusalOf(refusal(data))).toBeNull();
    expect(sourceRefusalOf(new Error("x"))).toBeNull();
    expect(sourceRefusalOf({ code: codes.conflict, data: { reason: "bad-name", message: "m" } })).toBeNull();
  });

  it("cuts a huge message to the reader's bound, and takes a __proto__ field as data, not as the prototype", () => {
    const refused = sourceRefusalOf(refusal({ reason: "bad-name", message: "m".repeat(500_000) }));
    expect(refused).toMatchObject({ reason: "bad-name" });
    expect(refused && "message" in refused ? refused.message.length : -1).toBeLessThanOrEqual(MAX_TEXT);
    const parsed: unknown = JSON.parse('{"reason":"bad-name","message":"m","__proto__":{"polluted":1}}');
    expect(sourceRefusalOf(refusal(parsed))).toEqual({ reason: "bad-name", message: "m" });
    expect(proto.polluted).toBeUndefined();
  });
});

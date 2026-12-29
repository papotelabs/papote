// The small parts of push on this device: whether the device can be alerted (pushSupport.ts), the
// record kept in localStorage (pushRecord.ts), the wire's readers (api/pushWire.ts), the front
// lease (pushFront.ts), the bridge to the bell (pushBridge.ts) and the words (pushWords.ts).

import { describe, expect, it } from "vitest";
import { RpcFailure } from "../src/api/rpc";
import { knownOf, pushIdOf, pushRefusedOf, pushStatusOf, subscribedIdOf, testOutcomeOf } from "../src/api/pushWire";
import { PUSH_CLICK } from "../src/push/message";
import { onPushClick, pushClickFromMessage, pushCovers, receivePushClick, setPushHooks, withdrawPushed } from "../src/state/pushBridge";
import { FRONT_RENEW_MS, createPushFront } from "../src/state/pushFront";
import { NO_RECORD, PUSH_RECORD_KEY, endpointFingerprint, parseRecord, recordStore, serializeRecord } from "../src/state/pushRecord";
import { deviceBlock, iosVersion, type DeviceFacts } from "../src/state/pushSupport";
import { noteWords, whyWords } from "../src/state/pushWords";

const CHROME: DeviceFacts = {
  secure: true, userAgent: "Mozilla/5.0 (Linux; Android 14) Chrome/130 Mobile", maxTouchPoints: 5, standalone: false,
  hasServiceWorker: true, hasPushManager: true, permission: "default",
};
const IPHONE = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_2 like Mac OS X) AppleWebKit/605.1.15 Version/17.2 Mobile/15E148 Safari/604.1";

describe("whether this device can be alerted", () => {
  it("reads iOS from the user agent, an iPad asking for desktop sites too", () => {
    expect(iosVersion(IPHONE, 5)).toEqual({ major: 17, minor: 2 });
    expect(iosVersion("Mozilla/5.0 (iPad; CPU OS 16_3 like Mac OS X)", 5)).toEqual({ major: 16, minor: 3 });
    expect(iosVersion("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Safari/605", 5)).toBe("ipad");
    expect(iosVersion("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Safari/605", 0)).toBeNull();
    expect(iosVersion(CHROME.userAgent, 5)).toBeNull();
  });

  it("names what stops it, in the order the person fixes it", () => {
    expect(deviceBlock(CHROME)).toBeNull();
    expect(deviceBlock({ ...CHROME, secure: false })).toBe("no-https");
    expect(deviceBlock({ ...CHROME, userAgent: "Mozilla/5.0 (iPhone; CPU iPhone OS 16_1 like Mac OS X)", hasPushManager: false })).toBe("ios-old");
    expect(deviceBlock({ ...CHROME, userAgent: IPHONE, hasPushManager: false })).toBe("ios-install");
    expect(deviceBlock({ ...CHROME, userAgent: IPHONE, standalone: true })).toBeNull();
    expect(deviceBlock({ ...CHROME, hasPushManager: false })).toBe("no-push");
    expect(deviceBlock({ ...CHROME, permission: null })).toBe("no-push");
    expect(deviceBlock({ ...CHROME, permission: "denied" })).toBe("blocked");
  });
});

describe("the record kept", () => {
  function memory(): Storage {
    const map = new Map<string, string>();
    return {
      get length() { return map.size; },
      clear: () => { map.clear(); },
      getItem: (k) => map.get(k) ?? null,
      key: (i) => [...map.keys()][i] ?? null,
      removeItem: (k) => { map.delete(k); },
      setItem: (k, v) => { map.set(k, v); },
    };
  }

  it("is the server's own: another server's reads as none", () => {
    const storage = memory();
    const mine = recordStore("papote.example.test", storage);
    const rec = { on: true, id: "ps_01JD3X9A2K0000000000000000", ep: "ab".repeat(32), sent: "{}" };
    mine.write(rec);
    expect(mine.read()).toEqual(rec);
    expect(recordStore("other.example.test", storage).read()).toEqual(NO_RECORD);
    expect(storage.getItem(PUSH_RECORD_KEY)).toBe(serializeRecord(rec, "papote.example.test"));
  });

  it("drops what does not read", () => {
    expect(parseRecord({ v: 1, server: "s", on: true, id: "nope", ep: "ab".repeat(32), sent: "{}" }, "s")).toEqual({ on: true, id: null, ep: null, sent: null });
    expect(parseRecord({ v: 1, server: "s", on: "yes", id: "ps_1", ep: "NOT HEX", sent: 3 }, "s")).toEqual({ on: false, id: "ps_1", ep: null, sent: null });
    expect(parseRecord({ v: 2, server: "s", on: true }, "s")).toEqual(NO_RECORD);
    expect(parseRecord("x", "s")).toEqual(NO_RECORD);
  });

  it("fingerprints the endpoint, never keeping it", async () => {
    const fp = await endpointFingerprint("https://fcm.googleapis.com/fcm/send/abc");
    expect(fp).toMatch(/^[0-9a-f]{64}$/);
    expect(await endpointFingerprint("https://fcm.googleapis.com/fcm/send/abd")).not.toBe(fp);
  });
});

describe("the wire's readers", () => {
  it("believe a status only with a key, and a known reason", () => {
    expect(pushStatusOf({ available: true, publicKey: "BAbc_-1" })).toEqual({ available: true, publicKey: "BAbc_-1" });
    expect(pushStatusOf({ available: true, publicKey: "not base64url!" })).toBeNull();
    expect(pushStatusOf({ available: true })).toBeNull();
    expect(pushStatusOf({ available: false, reason: "no-https-origin" })).toEqual({ available: false, reason: "no-https-origin" });
    expect(pushStatusOf({ available: false, reason: "later" })).toEqual({ available: false });
    expect(pushStatusOf({})).toBeNull();
  });

  it("read ids, `known` and outcomes", () => {
    expect(pushIdOf("ps_01JD3X9A2K0000000000000000")).toBe("ps_01JD3X9A2K0000000000000000");
    expect(pushIdOf("ps_")).toBeNull();
    expect(subscribedIdOf({ id: "ps_1" })).toBe("ps_1");
    expect(subscribedIdOf(null)).toBeNull();
    expect(knownOf({ known: false })).toBe(false);
    expect(knownOf({})).toBeNull();
    expect(testOutcomeOf({ outcome: "too-soon" })).toBe("too-soon");
    expect(testOutcomeOf({ outcome: "x" })).toBeNull();
    expect(testOutcomeOf(3)).toBeNull();
  });

  it("read a refusal's reason and host", () => {
    const failure = (data: unknown) => new RpcFailure({ code: -32602, message: "no", data });
    expect(pushRefusedOf(failure({ reason: "unknown-push-service", host: "push.example.net" }))).toEqual({ reason: "unknown-push-service", host: "push.example.net" });
    expect(pushRefusedOf(failure({ reason: "session-ended" }))).toEqual({ reason: "session-ended" });
    expect(pushRefusedOf(failure({ reason: "later" }))).toBeNull();
    expect(pushRefusedOf(failure(undefined))).toBeNull();
    expect(pushRefusedOf("text")).toBeNull();
  });
});

describe("the front lease", () => {
  it("is sent when it changes, renewed while in front, and ended on leaving", () => {
    const sent: boolean[] = [];
    const timer: { tick: (() => void) | null; every: number } = { tick: null, every: 0 };
    const front = createPushFront({ send: (f) => { sent.push(f); }, every: (fn, ms) => { timer.every = ms; timer.tick = fn; return () => { timer.tick = null; }; } });
    front.renew();
    front.set(false);
    expect(sent).toEqual([]);
    front.set(true);
    front.set(true);
    expect(timer.every).toBe(FRONT_RENEW_MS);
    timer.tick?.();
    front.renew();
    front.set(false);
    expect(timer.tick).toBeNull();
    expect(sent).toEqual([true, true, true, false]);
  });
});

describe("the bridge to the bell", () => {
  it("covers nothing until push says so", () => {
    expect(pushCovers()).toBe(false);
    const withdrawn: string[] = [];
    setPushHooks({ covers: () => true, withdraw: (t) => { withdrawn.push(...t); } });
    expect(pushCovers()).toBe(true);
    withdrawPushed(["n_1"]);
    expect(withdrawn).toEqual(["n_1"]);
    setPushHooks({ covers: () => false, withdraw: () => undefined });
  });

  it("holds a click heard before the bell listens, then hands it over", () => {
    const click = { type: PUSH_CLICK, id: "n_1", href: "/w/dev" } as const;
    receivePushClick(click);
    const heard: unknown[] = [];
    onPushClick((c) => { heard.push(c); });
    expect(heard).toEqual([click]);
    receivePushClick({ ...click, id: "n_2" });
    expect(heard).toHaveLength(2);
  });

  it("believes only this origin's push worker", () => {
    const origin = "https://papote.example.test";
    const data = { type: PUSH_CLICK, id: "n_1", href: "/w/dev" };
    const source = { scriptURL: `${origin}/push-worker.js` };
    expect(pushClickFromMessage({ origin, source, data }, origin)).toEqual(data);
    expect(pushClickFromMessage({ origin: "https://evil.example", source, data }, origin)).toBeNull();
    expect(pushClickFromMessage({ origin, source: { scriptURL: `${origin}/other.js` }, data }, origin)).toBeNull();
    expect(pushClickFromMessage({ origin, source: null, data }, origin)).toBeNull();
    expect(pushClickFromMessage({ origin, source, data: { ...data, href: "//evil.example" } }, origin)).toBeNull();
  });
});

describe("the words", () => {
  it("say why, naming the push service", () => {
    expect(whyWords("unknown-push-service", "push.example.net")).toContain("(push.example.net)");
    expect(whyWords("ios-install")).toContain("Add to Home Screen");
    expect(whyWords("unavailable")).not.toBe("");
  });

  it("say what a press came to", () => {
    expect(noteWords({ kind: "test", outcome: "delivered" }).bad).toBe(false);
    expect(noteWords({ kind: "test", outcome: "gone" })).toMatchObject({ bad: true });
    expect(noteWords({ kind: "test-failed", message: "closed" }).text).toContain("closed");
    expect(noteWords({ kind: "dismissed" }).bad).toBe(true);
    expect(noteWords({ kind: "refused", why: "bad-keys" }).text).toContain("keys");
    expect(noteWords({ kind: "failed", message: "boom" }).text).toContain("boom");
    expect(noteWords({ kind: "off-untold" }).bad).toBe(false);
  });
});

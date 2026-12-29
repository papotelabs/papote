// Notifications on this device (state/push.ts): where push stands, turning it on from the press and
// off, a test, and the browser's subscription and the server's kept in step at each connection.

import { describe, expect, it } from "vitest";
import { RpcFailure } from "../src/api/rpc";
import { base64url, fromBase64url } from "../src/state/push";
import { KEY, PREFS, keyText, rig } from "./pushRig";

/** A settled turn-on: on, with an id the server gave. */
async function turnedOn(r: ReturnType<typeof rig>) {
  await r.push.check();
  await r.push.turnOn();
  return r;
}

describe("where push stands", () => {
  it("is an error with a retry when the status cannot be read, never 'cannot'", async () => {
    const r = rig();
    r.answers["push.status"] = () => Promise.reject(new Error("the socket closed"));
    await r.push.check();
    expect(r.push.view()).toEqual({ kind: "error", message: "the socket closed" });
    r.answers["push.status"] = () => Promise.resolve({ available: true });
    await r.push.check();
    expect(r.push.view().kind).toBe("error");
    r.answers["push.status"] = () => Promise.resolve({ available: true, publicKey: KEY });
    await r.push.check();
    expect(r.push.view()).toEqual({ kind: "off" });
  });

  it("is absent on a server that is not remote, and says the server's reason otherwise", async () => {
    const r = rig();
    r.answers["push.status"] = () => Promise.resolve({ available: false, reason: "not-remote" });
    await r.push.check();
    expect(r.push.view()).toEqual({ kind: "absent" });
    r.answers["push.status"] = () => Promise.resolve({ available: false, reason: "secret-store-unavailable" });
    await r.push.check();
    expect(r.push.view()).toEqual({ kind: "blocked", why: "secret-store-unavailable" });
    r.answers["push.status"] = () => Promise.resolve({ available: false, reason: "a-newer-reason" });
    await r.push.check();
    expect(r.push.view()).toEqual({ kind: "blocked", why: "unavailable" });
  });

  it("says what stops this device, and registers no worker then", async () => {
    const r = rig();
    r.facts.permission = "denied";
    await r.push.check();
    expect(r.push.view()).toEqual({ kind: "blocked", why: "blocked" });
    expect(r.log).toEqual([]);
  });

  it("asks nothing before the connection is ready", async () => {
    const r = rig();
    r.state.ready = false;
    await r.push.check();
    expect(r.calls).toEqual([]);
    expect(r.push.view()).toEqual({ kind: "checking" });
  });

  it("is an error when the worker does not start", async () => {
    const r = rig({ register: () => Promise.reject(new Error("the notification worker did not start")) });
    await r.push.check();
    expect(r.push.view()).toEqual({ kind: "error", message: "the notification worker did not start" });
  });
});

describe("turning it on", () => {
  it("asks the permission first thing in the press, then subscribes with the preferences", async () => {
    const r = rig();
    r.facts.permission = "default";
    await r.push.check();
    const pressing = r.push.turnOn();
    // Before any wait: Safari asks only inside the press.
    expect(r.log).toEqual(["register", "prompt"]);
    expect(r.push.busy()).toBe("on");
    await pressing;
    expect(r.push.busy()).toBeNull();
    const [params] = r.sent("push.subscribe");
    expect(params).toEqual({ endpoint: "https://fcm.googleapis.com/fcm/send/e1", p256dh: base64url(new Uint8Array(65).fill(7).buffer), auth: base64url(new Uint8Array(16).fill(7).buffer), prefs: PREFS });
    expect(r.state.record).toEqual({ on: true, id: "ps_1", ep: "fp-e1", sent: JSON.stringify(PREFS) });
    expect(r.push.view()).toEqual({ kind: "on" });
    expect(r.push.covers()).toBe(true);
    // Never the endpoint nor the keys in the record.
    expect(JSON.stringify(r.state.record)).not.toContain("fcm.googleapis.com");
  });

  it("does not prompt when the permission is granted already", async () => {
    const r = rig();
    await turnedOn(r);
    expect(r.log).not.toContain("prompt");
  });

  it("stays off when the prompt is closed, or blocked when refused", async () => {
    const r = rig();
    r.facts.permission = "default";
    r.state.permissionAnswer = "default";
    await r.push.check();
    await r.push.turnOn();
    expect(r.push.note()).toEqual({ kind: "dismissed" });
    expect(r.state.record.on).toBe(false);
    r.state.permissionAnswer = "denied";
    await r.push.turnOn();
    expect(r.push.view()).toEqual({ kind: "blocked", why: "blocked" });
    expect(r.sent("push.subscribe")).toEqual([]);
  });

  it("says why when the server refuses the subscription, and stays off", async () => {
    const r = rig();
    r.answers["push.subscribe"] = () => Promise.reject(new RpcFailure({ code: -32602, message: "no", data: { reason: "unknown-push-service", host: "push.example.net" } }));
    await turnedOn(r);
    expect(r.push.note()).toEqual({ kind: "refused", why: "unknown-push-service", host: "push.example.net" });
    expect(r.state.record.on).toBe(false);
    expect(r.push.view()).toEqual({ kind: "off" });
  });

  it("says what failed when the call fails otherwise", async () => {
    const r = rig();
    r.answers["push.subscribe"] = () => Promise.reject(new Error("timed out"));
    await turnedOn(r);
    expect(r.push.note()).toEqual({ kind: "failed", message: "timed out" });
    r.answers["push.subscribe"] = () => Promise.resolve({ id: "not an id" });
    await r.push.turnOn();
    expect(r.push.note()?.kind).toBe("failed");
    expect(r.state.record.on).toBe(false);
  });
});

describe("keeping in step at each connection", () => {
  it("sends the preferences when all agrees", async () => {
    const r = await turnedOn(rig());
    r.calls.length = 0;
    await r.push.check();
    expect(r.calls.map((c) => c.method)).toEqual(["push.status", "push.updatePrefs"]);
    expect(r.sent("push.updatePrefs")).toEqual([{ id: "ps_1", prefs: PREFS }]);
  });

  it("subscribes again, passing the old id, when the server no longer knows it", async () => {
    const r = await turnedOn(rig());
    r.answers["push.updatePrefs"] = () => Promise.resolve({ known: false });
    await r.push.check();
    expect(r.sent("push.subscribe").at(-1)).toMatchObject({ previous: "ps_1" });
    expect(r.state.record.id).toBe("ps_2");
  });

  it("makes a new subscription when the server's key changed", async () => {
    const r = await turnedOn(rig());
    const newKey = keyText(5);
    r.answers["push.status"] = () => Promise.resolve({ available: true, publicKey: newKey });
    await r.push.check();
    expect(r.log).toContain("browser unsubscribe https://fcm.googleapis.com/fcm/send/e1");
    expect(r.sent("push.subscribe").at(-1)).toMatchObject({ endpoint: "https://fcm.googleapis.com/fcm/send/e2", previous: "ps_1" });
    expect(new Uint8Array(r.sub()?.options.applicationServerKey ?? new ArrayBuffer(0))).toEqual(fromBase64url(newKey));
  });

  it("subscribes again when the browser's subscription vanished or changed", async () => {
    const r = await turnedOn(rig());
    r.setSub(null);
    await r.push.check();
    expect(r.sent("push.subscribe").at(-1)).toMatchObject({ endpoint: "https://fcm.googleapis.com/fcm/send/e2", previous: "ps_1" });
    // The browser renewed it by itself (another endpoint, the same key).
    r.setSub(r.makeSub(fromBase64url(KEY)));
    await r.push.check();
    expect(r.sent("push.subscribe").at(-1)).toMatchObject({ endpoint: "https://fcm.googleapis.com/fcm/send/e3", previous: "ps_2" });
  });

  it("does nothing when the person turned it off, or the permission is gone", async () => {
    const r = rig();
    await r.push.check();
    expect(r.calls.map((c) => c.method)).toEqual(["push.status"]);
    const on = await turnedOn(rig());
    on.facts.permission = "denied";
    on.calls.length = 0;
    await on.push.check();
    expect(on.calls.map((c) => c.method)).toEqual(["push.status"]);
    expect(on.state.record.on).toBe(true);
  });

  it("tells the server of a turn-off it could not hear", async () => {
    const r = rig();
    r.state.record = { on: false, id: "ps_9", ep: null, sent: null };
    await r.push.check();
    expect(r.sent("push.unsubscribe")).toEqual([{ id: "ps_9" }]);
    expect(r.state.record.id).toBeNull();
  });
});

describe("turning it off", () => {
  it("removes the server's id and the browser's subscription", async () => {
    const r = await turnedOn(rig());
    await r.push.turnOff();
    expect(r.sent("push.unsubscribe")).toEqual([{ id: "ps_1" }]);
    expect(r.sub()).toBeNull();
    expect(r.state.record).toEqual({ on: false, id: null, ep: null, sent: null });
    expect(r.push.view()).toEqual({ kind: "off" });
    expect(r.push.covers()).toBe(false);
  });

  it("ends off when pressed during a resubscribe", async () => {
    const r = await turnedOn(rig());
    let release: () => void = () => undefined;
    r.answers["push.updatePrefs"] = () => Promise.resolve({ known: false });
    r.answers["push.subscribe"] = () => new Promise((resolve) => { release = () => { resolve({ id: "ps_late" }); }; });
    const checking = r.push.check();
    // The resubscribe holds the lock; the turn-off waits for it.
    await vi_waitFor(() => r.sent("push.subscribe").length === 2);
    const off = r.push.turnOff();
    release();
    await Promise.all([checking, off]);
    expect(r.sent("push.unsubscribe")).toEqual([{ id: "ps_late" }]);
    expect(r.state.record).toEqual({ on: false, id: null, ep: null, sent: null });
    expect(r.push.view()).toEqual({ kind: "off" });
  });

  it("says when the server could not be told", async () => {
    const r = await turnedOn(rig());
    r.answers["push.unsubscribe"] = () => Promise.reject(new Error("closed"));
    await r.push.turnOff();
    expect(r.push.note()).toEqual({ kind: "off-untold" });
    expect(r.state.record.on).toBe(false);
  });
});

describe("a test", () => {
  it("says each outcome", async () => {
    const r = await turnedOn(rig());
    for (const outcome of ["delivered", "gone", "refused", "unreachable", "too-soon"] as const) {
      r.answers["push.test"] = () => Promise.resolve({ outcome });
      await r.push.test();
      expect(r.push.note()).toEqual({ kind: "test", outcome });
    }
    expect(r.sent("push.test").at(-1)).toEqual({ id: "ps_1" });
  });

  it("says a failure, an answer that does not read, and a device with no id", async () => {
    const r = await turnedOn(rig());
    r.answers["push.test"] = () => Promise.reject(new Error("closed"));
    await r.push.test();
    expect(r.push.note()).toEqual({ kind: "test-failed", message: "closed" });
    r.answers["push.test"] = () => Promise.resolve({ outcome: "exploded" });
    await r.push.test();
    expect(r.push.note()?.kind).toBe("test-failed");
    const off = rig();
    await off.push.test();
    expect(off.push.note()).toEqual({ kind: "test", outcome: "gone" });
  });
});

describe("the rest", () => {
  it("tells the server whether Papote is in front, only while push is on here", async () => {
    const r = rig();
    await r.push.check();
    r.push.front(true);
    expect(r.sent("push.front")).toEqual([]);
    await r.push.turnOn();
    r.push.front(true);
    r.push.front(false);
    expect(r.sent("push.front")).toEqual([{ id: "ps_1", front: true }, { id: "ps_1", front: false }]);
  });

  it("forgets the id and drops the browser's subscription at a sign-out", async () => {
    const r = await turnedOn(rig());
    await r.push.forget();
    expect(r.state.record).toEqual({ on: false, id: null, ep: null, sent: null });
    expect(r.sub()).toBeNull();
    const broken = rig({ existing: () => Promise.reject(new Error("no")) });
    await expect(broken.push.forget()).resolves.toBeUndefined();
  });

  it("closes the worker's notifications of entries read", async () => {
    const r = rig();
    r.push.withdraw(["n_1"]);
    await r.push.check();
    r.push.withdraw(["n_1", "n_2"]);
    r.push.withdraw([]);
    await vi_waitFor(() => r.closed.length === 2);
    expect(r.closed).toEqual(["n_1", "n_2"]);
  });

  it("follows another window's wish", async () => {
    const r = rig();
    await r.push.check();
    r.state.record = { on: true, id: "ps_7", ep: null, sent: null };
    r.push.reread();
    expect(r.push.view()).toEqual({ kind: "on" });
  });

  it("writes base64url both ways", () => {
    const bytes = Uint8Array.from({ length: 65 }, (_, i) => 255 - i);
    const text = base64url(bytes.buffer);
    expect(text).not.toMatch(/[+/=]/);
    expect(fromBase64url(text)).toEqual(bytes);
  });

  it("drops the padding of any length, and only the padding", () => {
    expect(base64url(new ArrayBuffer(0))).toBe("");
    expect(base64url(Uint8Array.of(0xfb).buffer)).toBe("-w");
    expect(base64url(Uint8Array.of(0xfb, 0xff).buffer)).toBe("-_8");
    expect(base64url(Uint8Array.of(0xfb, 0xff, 0xbf).buffer)).toBe("-_-_");
  });
});

/** Waits for `done`, a microtask turn at a time (no clock involved). */
async function vi_waitFor(done: () => boolean): Promise<void> {
  for (let i = 0; i < 200 && !done(); i++) await Promise.resolve();
  if (!done()) throw new Error("never came");
}

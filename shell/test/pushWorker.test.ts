// The push service worker's entry (src/push/sw.ts) against a fake worker scope: it takes over at
// once, shows a notification for every push (a plain one for what does not read), and a click
// closes it and opens its place.

import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";
import { PUSH_CLICK } from "../src/push/message";

type Handler = (event: Record<string, unknown>) => void;
const handlers = new Map<string, Handler>();
const shown: { title: string; options: Record<string, unknown> }[] = [];
const opened: string[] = [];
const calls: string[] = [];

beforeAll(async () => {
  vi.stubGlobal("addEventListener", (type: string, fn: Handler) => { handlers.set(type, fn); });
  vi.stubGlobal("location", { origin: "https://papote.example.test" });
  vi.stubGlobal("skipWaiting", () => { calls.push("skipWaiting"); return Promise.resolve(); });
  vi.stubGlobal("registration", {
    showNotification: (title: string, options: Record<string, unknown>) => { shown.push({ title, options }); return Promise.resolve(); },
  });
  vi.stubGlobal("clients", {
    matchAll: () => Promise.resolve([]),
    openWindow: (url: string) => { opened.push(url); return Promise.resolve(null); },
    claim: () => { calls.push("claim"); return Promise.resolve(); },
  });
  await import("../src/push/sw");
});
afterAll(() => { vi.unstubAllGlobals(); });

/** Fires `type` with `fields`; answers what it waited on. */
async function fire(type: string, fields: Record<string, unknown> = {}): Promise<void> {
  const waits: Promise<unknown>[] = [];
  const handler = handlers.get(type);
  if (handler === undefined) throw new Error(`no ${type} handler`);
  handler({ ...fields, waitUntil: (p: Promise<unknown>) => { waits.push(p); } });
  await Promise.all(waits);
}

describe("the push worker", () => {
  it("takes over at once, and hears no fetch", async () => {
    await fire("install");
    await fire("activate");
    expect(calls).toEqual(["skipWaiting", "claim"]);
    expect(handlers.has("fetch")).toBe(false);
  });

  it("shows every push, a plain one for what does not read", async () => {
    shown.length = 0;
    await fire("push", { data: { json: () => ({ v: 1, id: "n_1", kind: "needs-you", workspace: "dev", conversation: "c_5", title: "Plan" }) } });
    await fire("push", { data: { json: () => { throw new SyntaxError("x"); } } });
    await fire("push", { data: null });
    expect(shown.map((s) => s.title)).toEqual(["Plan needs you", "Papote", "Papote"]);
    expect(shown[0]?.options).toMatchObject({ tag: "n_1", icon: "/icons/icon-192.png", data: { type: PUSH_CLICK, id: "n_1", href: "/w/dev?c=c_5" } });
  });

  it("closes a clicked notification and opens its place", async () => {
    const closed: string[] = [];
    await fire("notificationclick", { notification: { data: { type: PUSH_CLICK, id: "n_1", href: "/w/dev?c=c_5" }, close: () => { closed.push("n_1"); } } });
    expect(closed).toEqual(["n_1"]);
    expect(opened).toEqual(["https://papote.example.test/w/dev?c=c_5"]);
  });
});

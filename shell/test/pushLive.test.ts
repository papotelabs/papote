// @vitest-environment jsdom
// Push wired to the page (state/pushLive.ts): nothing in the desktop app nor a local sidecar; in a
// browser tab of a remote Papote, the worker registered at each connection, the subscription made
// from the press, the front lease, the clicks the worker tells, the bell's hooks and the record
// shared with the other windows. The browser's worker and push service, and the server, are fakes.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { pushClick } from "../src/push/message";
import { NO_RECORD, PUSH_RECORD_KEY, serializeRecord } from "../src/state/pushRecord";
import { KEY } from "./pushRig";

interface Env {
  browser: boolean;
  tauri: boolean;
  ready: (() => void)[];
  calls: { method: string; params: unknown }[];
  setFront: ((front: boolean) => unknown) | null;
  forget: unknown;
}
const env = vi.hoisted((): Env => ({ browser: true, tauri: false, ready: [], calls: [], setFront: null, forget: null }));

vi.mock("../src/api/launch", () => ({ isBrowserMode: () => env.browser }));
vi.mock("../src/state/external", () => ({ isTauri: () => env.tauri }));
vi.mock("../src/state/browserAuth", () => ({ setPushForget: (fn: unknown) => { env.forget = fn; } }));
vi.mock("../src/state/appFront", async () => {
  const { createSignal } = await import("solid-js");
  const [front, setFront] = createSignal(false);
  env.setFront = setFront;
  return { appInFront: front };
});
vi.mock("../src/state/client", () => {
  const answers: Record<string, unknown> = {
    "push.status": { available: true, publicKey: KEY },
    "push.subscribe": { id: "ps_1" },
    "push.updatePrefs": { known: true },
    "push.unsubscribe": { removed: true },
    "push.front": {},
  };
  return {
    connection: {
      request: (method: string, params: unknown) => {
        env.calls.push({ method, params });
        return Promise.resolve(answers[method]);
      },
      isReady: () => true,
      onReady: (fn: () => void) => { env.ready.push(fn); },
    },
    messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
  };
});

const WORKER = `${location.origin}/push-worker.js`;

/** A browser's service workers and push service, as far as pushLive.ts reaches them. */
function fakeBrowser(readyNever = false) {
  const shown = [{ tag: "n_1", close: vi.fn() }, { tag: "n_2", close: vi.fn() }];
  let sub: unknown = null;
  const registration = {
    pushManager: {
      getSubscription: () => Promise.resolve(sub),
      subscribe: vi.fn((opts: { applicationServerKey: Uint8Array }) => {
        sub = {
          endpoint: "https://push.example/send/abc",
          getKey: (name: string) => new Uint8Array(name === "p256dh" ? 65 : 16).fill(5).buffer,
          options: { applicationServerKey: opts.applicationServerKey.slice().buffer },
          unsubscribe: () => Promise.resolve(true),
        };
        return Promise.resolve(sub);
      }),
    },
    getNotifications: vi.fn(({ tag }: { tag: string }) => Promise.resolve(shown.filter((s) => s.tag === tag))),
  };
  const listeners: ((e: unknown) => void)[] = [];
  const container = {
    register: vi.fn(() => Promise.resolve(registration)),
    ready: readyNever ? new Promise<never>(() => undefined) : Promise.resolve(registration),
    getRegistration: vi.fn(() => Promise.resolve(registration)),
    addEventListener: vi.fn((_: string, fn: (e: unknown) => void) => { listeners.push(fn); }),
    startMessages: vi.fn(),
  };
  Object.defineProperty(navigator, "serviceWorker", { value: container, configurable: true });
  return { container, registration, shown, listeners, sub: () => sub };
}

async function load() {
  vi.resetModules();
  const live = await import("../src/state/pushLive");
  const bridge = await import("../src/state/pushBridge");
  const prefs = await import("../src/state/notificationPrefs");
  return { live, bridge, prefs };
}

const sent = (method: string) => env.calls.filter((c) => c.method === method).map((c) => c.params);
const until = (check: () => boolean) => vi.waitFor(() => { expect(check()).toBe(true); }, { timeout: 3000 });
const connect = () => { for (const fn of env.ready) fn(); };

beforeEach(() => {
  env.browser = true;
  env.tauri = false;
  env.ready = [];
  env.calls = [];
  env.forget = null;
  localStorage.clear();
  vi.stubGlobal("Notification", { permission: "granted", requestPermission: () => Promise.resolve("granted") });
  vi.stubGlobal("PushManager", {});
  vi.stubGlobal("isSecureContext", true);
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  Reflect.deleteProperty(navigator, "serviceWorker");
});

describe("where push applies", () => {
  it("does nothing in the desktop app nor a local sidecar: no worker, no push.* call, no listener", async () => {
    const cases: [boolean, boolean][] = [[true, true], [false, false]];
    for (const [browser, tauri] of cases) {
      env.browser = browser;
      env.tauri = tauri;
      const b = fakeBrowser();
      const { live } = await load();
      expect(live.pushApplies()).toBe(false);
      live.listenForPushClicks();
      live.startPush();
      connect();
      expect(b.container.addEventListener).not.toHaveBeenCalled();
      expect(b.container.register).not.toHaveBeenCalled();
      expect(env.ready).toHaveLength(0);
      expect(env.forget).toBeNull();
    }
    expect(env.calls).toEqual([]);
  });
});

describe("clicks the worker tells", () => {
  it("hands this origin's push worker's click to the bell, and ignores any other message", async () => {
    const b = fakeBrowser();
    const { live, bridge } = await load();
    live.listenForPushClicks();
    expect(b.container.startMessages).toHaveBeenCalledOnce();
    const heard = vi.fn();
    bridge.onPushClick(heard);
    const click = pushClick("n_1", "/");
    const tell = (e: unknown) => { for (const fn of b.listeners) fn(e); };
    tell({ origin: "https://elsewhere.example", source: { scriptURL: WORKER }, data: click });
    tell({ origin: location.origin, source: { scriptURL: `${location.origin}/other.js` }, data: click });
    tell({ origin: location.origin, source: { scriptURL: WORKER }, data: { type: "other" } });
    expect(heard).not.toHaveBeenCalled();
    tell({ origin: location.origin, source: { scriptURL: WORKER }, data: click });
    expect(heard).toHaveBeenCalledWith(click);
  });
});

describe("push in a browser tab of a remote Papote", () => {
  it("registers at the connection, turns on from the press, keeps the lease and the bell's hooks", async () => {
    const b = fakeBrowser();
    const { live, bridge, prefs } = await load();
    live.startPush();
    live.startPush();
    expect(env.ready).toHaveLength(1);
    expect(typeof env.forget).toBe("function");

    connect();
    await until(() => live.pushDevice.view().kind === "off");
    expect(b.container.register).toHaveBeenCalledWith("/push-worker.js", { scope: "/", updateViaCache: "none" });
    expect(bridge.pushCovers()).toBe(false);
    env.setFront?.(true);
    expect(sent("push.front")).toEqual([]);

    await live.pushDevice.turnOn();
    expect(live.pushDevice.view().kind).toBe("on");
    expect(b.registration.pushManager.subscribe).toHaveBeenCalledWith(expect.objectContaining({ userVisibleOnly: true }));
    const stored = localStorage.getItem(PUSH_RECORD_KEY) ?? "";
    expect(stored).toContain("ps_1");
    expect(stored).not.toContain("push.example");
    expect(bridge.pushCovers()).toBe(true);
    await until(() => sent("push.front").length === 1);
    expect(sent("push.front")).toEqual([{ id: "ps_1", front: true }]);

    window.dispatchEvent(new Event("pagehide"));
    window.dispatchEvent(new Event("pageshow"));
    await until(() => sent("push.front").length === 3);
    expect(sent("push.front").slice(1)).toEqual([{ id: "ps_1", front: false }, { id: "ps_1", front: true }]);

    bridge.withdrawPushed(["n_1"]);
    await until(() => b.shown[0]?.close.mock.calls.length === 1);
    expect(b.shown[1]?.close).not.toHaveBeenCalled();

    prefs.updatePrefs((p) => { p.nightly = !p.nightly; });
    await until(() => sent("push.updatePrefs").length === 1);

    // Turned off in another window: this one follows the shared record.
    localStorage.setItem(PUSH_RECORD_KEY, serializeRecord({ ...NO_RECORD }, location.host));
    window.dispatchEvent(new StorageEvent("storage", { key: PUSH_RECORD_KEY }));
    expect(live.pushDevice.view().kind).toBe("off");
  });

  it("says so when the worker does not start in time", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    fakeBrowser(true);
    const { live } = await load();
    live.startPush();
    connect();
    await vi.waitFor(() => { expect(fakeTimersPending()).toBe(true); });
    await vi.advanceTimersByTimeAsync(15_000);
    await until(() => live.pushDevice.view().kind === "error");
    expect(live.pushDevice.view()).toEqual({ kind: "error", message: "the notification worker did not start" });
  });
});

function fakeTimersPending(): boolean {
  return vi.getTimerCount() > 0;
}

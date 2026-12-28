// A fake browser, server and storage for createPush (state/push.ts): every call recorded, every
// answer replaceable, one lock as Web Locks gives.

import type { PushPrefs } from "@bindings/PushPrefs";
import { base64url, createPush, type BrowserSub, type PushDeps, type PushReg } from "../src/state/push";
import { NO_RECORD, type PushRecord } from "../src/state/pushRecord";
import type { DeviceFacts } from "../src/state/pushSupport";

/** A server key: 65 bytes, as base64url. */
export function keyText(seed: number): string {
  return base64url(Uint8Array.from({ length: 65 }, (_, i) => (i * seed) % 256).buffer);
}
export const KEY = keyText(3);

export const PREFS: PushPrefs = { kinds: ["needs-you"], showText: true, workspaces: {}, dndUntil: null, nightly: false, timeZone: "Europe/Paris" };

export function rig(over: Partial<PushDeps> = {}) {
  const calls: { method: string; params: unknown }[] = [];
  let ids = 0;
  const answers: Record<string, (params: unknown) => Promise<unknown>> = {
    "push.status": () => Promise.resolve({ available: true, publicKey: KEY }),
    "push.subscribe": () => Promise.resolve({ id: `ps_${String((ids += 1))}` }),
    "push.updatePrefs": () => Promise.resolve({ known: true }),
    "push.unsubscribe": () => Promise.resolve({ removed: true }),
    "push.test": () => Promise.resolve({ outcome: "delivered" }),
    "push.front": () => Promise.resolve({}),
  };
  const facts: DeviceFacts = {
    secure: true, userAgent: "Mozilla/5.0 (X11; Linux x86_64) Chrome/130", maxTouchPoints: 0, standalone: false,
    hasServiceWorker: true, hasPushManager: true, permission: "granted",
  };
  const record: PushRecord = { ...NO_RECORD };
  const state = { record, ready: true, prefs: PREFS, endpoints: 0, permissionAnswer: "granted" as NotificationPermission };
  const log: string[] = [];
  const closed: string[] = [];
  let sub: BrowserSub | null = null;

  const makeSub = (key: Uint8Array): BrowserSub => {
    state.endpoints += 1;
    const mine: BrowserSub = {
      endpoint: `https://fcm.googleapis.com/fcm/send/e${String(state.endpoints)}`,
      getKey: (name) => new Uint8Array(name === "p256dh" ? 65 : 16).fill(7).buffer,
      options: { applicationServerKey: key.slice().buffer },
      unsubscribe: () => {
        log.push(`browser unsubscribe ${mine.endpoint}`);
        if (sub === mine) sub = null;
        return Promise.resolve(true);
      },
    };
    return mine;
  };
  const reg: PushReg = {
    getSubscription: () => Promise.resolve(sub),
    subscribe: (key) => {
      sub = makeSub(key);
      log.push(`browser subscribe ${sub.endpoint}`);
      return Promise.resolve(sub);
    },
    closeTagged: (tags) => { closed.push(...tags); return Promise.resolve(); },
  };
  let chain: Promise<unknown> = Promise.resolve();
  const deps: PushDeps = {
    call: (method, params) => {
      calls.push({ method, params });
      const answer = answers[method];
      return answer === undefined ? Promise.reject(new Error(`no ${method}`)) : answer(params);
    },
    isReady: () => state.ready,
    facts: () => facts,
    requestPermission: () => {
      log.push("prompt");
      facts.permission = state.permissionAnswer;
      return Promise.resolve(state.permissionAnswer);
    },
    register: () => { log.push("register"); return Promise.resolve(reg); },
    existing: () => Promise.resolve(reg),
    store: { read: () => ({ ...state.record }), write: (r) => { state.record = { ...r }; return true; } },
    prefs: () => state.prefs,
    // Opaque, as the real SHA-256 is: the endpoint's last segment alone tells them apart.
    fingerprint: (endpoint) => Promise.resolve(`fp-${endpoint.slice(endpoint.lastIndexOf("/") + 1)}`),
    lock: <T,>(fn: () => Promise<T>) => {
      const run = chain.then(fn, fn);
      chain = run.catch(() => undefined);
      return run;
    },
    messageOf: (e) => (e instanceof Error ? e.message : String(e)),
    setTimer: (fn, ms) => setTimeout(fn, ms),
    clearTimer: (t) => { clearTimeout(t as ReturnType<typeof setTimeout>); },
    ...over,
  };
  const push = createPush(deps);
  const sent = (method: string) => calls.filter((c) => c.method === method).map((c) => c.params);
  return {
    push, deps, calls, answers, facts, state, log, closed, sent, reg,
    sub: () => sub,
    /** The browser's subscription is replaced (a key change elsewhere, or it lapsed). */
    setSub: (s: BrowserSub | null) => { sub = s; },
    makeSub,
  };
}

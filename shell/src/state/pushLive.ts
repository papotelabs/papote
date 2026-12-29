// Push on this device wired to the page (state/push.ts holds the logic): only in a browser tab of a
// remote Papote (browser mode, never the desktop app nor a local sidecar, where no worker is
// registered and no `push.*` call is sent). The service worker, the connection, the preferences,
// the front lease (pushFront.ts), the clicks the worker tells this window (pushBridge.ts) and the
// sign-out (browserAuth.ts).
//
// Two tabs share one subscription. Their operations take turns under a Web Lock of the origin; a
// browser without Web Locks (Safari before 15.4) takes turns within the tab only, and two of its
// tabs could both subscribe: the server then keeps the endpoint once (the same endpoint replaces
// its row), and the id each records is checked at the next connection (`known`).

import { createEffect, createMemo, createRoot, on } from "solid-js";
import type { Method, Methods } from "../api/rpc";
import { isBrowserMode } from "../api/launch";
import { PUSH_SCOPE, PUSH_WORKER_PATH } from "../push/message";
import { appInFront } from "./appFront";
import { setPushForget } from "./browserAuth";
import { connection, messageOf } from "./client";
import { isTauri } from "./external";
import { notificationPrefs } from "./notificationPrefs";
import { createPush, type PushReg } from "./push";
import { pushClickFromMessage, receivePushClick, setPushHooks } from "./pushBridge";
import { createPushFront } from "./pushFront";
import { browserTimeZone, pushPrefsOf } from "./pushPrefs";
import { PUSH_RECORD_KEY, endpointFingerprint, recordStore } from "./pushRecord";
import { deviceFacts } from "./pushSupport";

/** How long the worker may take to become active. */
const READY_WAIT_MS = 15_000;
/** How long a `push.*` call may take. */
const CALL_WAIT_MS = 20_000;

/** Whether push applies to this page: a browser tab served by a remote papote-server. */
export function pushApplies(): boolean {
  return isBrowserMode() && !isTauri();
}

function serviceWorkers(): ServiceWorkerContainer | null {
  return typeof navigator !== "undefined" && "serviceWorker" in navigator ? navigator.serviceWorker : null;
}

function asReg(r: ServiceWorkerRegistration): PushReg {
  return {
    getSubscription: () => r.pushManager.getSubscription(),
    subscribe: (key) => r.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: key as Uint8Array<ArrayBuffer> }),
    closeTagged: async (tags) => {
      for (const tag of tags) {
        for (const shown of await r.getNotifications({ tag })) shown.close();
      }
    },
  };
}

/** Registers the worker and waits for it to be active, at most `READY_WAIT_MS`. */
async function register(): Promise<PushReg> {
  const container = serviceWorkers();
  if (container === null) throw new Error("this browser has no service workers");
  await container.register(PUSH_WORKER_PATH, { scope: PUSH_SCOPE, updateViaCache: "none" });
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<never>((_, reject) => {
    timer = setTimeout(() => { reject(new Error("the notification worker did not start")); }, READY_WAIT_MS);
  });
  try {
    return asReg(await Promise.race([container.ready, late]));
  } finally {
    clearTimeout(timer);
  }
}

async function existing(): Promise<PushReg | null> {
  const r = await serviceWorkers()?.getRegistration(PUSH_SCOPE);
  return r === undefined ? null : asReg(r);
}

/** One operation at a time across the origin's windows; within this tab where Web Locks are missing. */
function lockOf(): <T>(fn: () => Promise<T>) => Promise<T> {
  const locks = typeof navigator === "undefined" ? undefined : (navigator as { locks?: LockManager }).locks;
  if (locks !== undefined && typeof locks.request === "function") return (fn) => locks.request("papote.push", () => fn());
  let chain: Promise<unknown> = Promise.resolve();
  return <T,>(fn: () => Promise<T>) => {
    const run = chain.then(fn, fn);
    chain = run.catch(() => undefined);
    return run;
  };
}

const timeZone = browserTimeZone();
const prefsNow = () => pushPrefsOf(notificationPrefs, timeZone);

/** Push on this device: Settings › Notifications reads it. */
export const pushDevice = createPush({
  call: (method, params) => connection.request(method as Method, params as Methods[Method]["params"], { timeoutMs: CALL_WAIT_MS }),
  isReady: () => connection.isReady(),
  facts: deviceFacts,
  requestPermission: () => Notification.requestPermission(),
  register,
  existing,
  store: recordStore(typeof location === "undefined" ? "" : location.host),
  prefs: prefsNow,
  fingerprint: (endpoint) => endpointFingerprint(endpoint),
  lock: lockOf(),
  messageOf,
  setTimer: (fn, ms) => setTimeout(fn, ms),
  clearTimer: (timer) => { clearTimeout(timer as ReturnType<typeof setTimeout>); },
});

/**
 * Hears the clicks the worker tells this window, from the page's first moments (main.tsx), so a
 * click that reaches a page still starting or at the sign-in screen is held until the bell takes it.
 */
export function listenForPushClicks(): void {
  const container = serviceWorkers();
  if (!pushApplies() || container === null) return;
  container.addEventListener("message", (e) => {
    const click = pushClickFromMessage(e, location.origin);
    if (click !== null) receivePushClick(click);
  });
  container.startMessages();
}

let started = false;

/** Starts push on this device; once, with the shell. Nothing outside a browser tab of a remote Papote. */
export function startPush(): void {
  if (started || !pushApplies()) return;
  started = true;
  setPushHooks({ covers: pushDevice.covers, withdraw: pushDevice.withdraw });
  setPushForget(pushDevice.forget);
  const front = createPushFront({
    send: (inFront) => { pushDevice.front(inFront); },
    every: (fn, ms) => {
      const timer = setInterval(fn, ms);
      return () => { clearInterval(timer); };
    },
  });
  connection.onReady(() => {
    void pushDevice.check().then(() => { front.renew(); });
  });
  window.addEventListener("storage", (e) => {
    if (e.key === PUSH_RECORD_KEY || e.key === null) pushDevice.reread();
  });
  const inFront = createRoot(() => {
    // Every change of what the server applies, here or in another window (the `storage` event).
    createEffect(on(() => JSON.stringify(prefsNow()), () => { pushDevice.prefsChanged(); }, { defer: true }));
    const memo = createMemo(() => pushDevice.view().kind === "on" && appInFront());
    createEffect(() => { front.set(memo()); });
    return memo;
  });
  // Leaving ends the lease at once; a page shown again from the back-forward cache takes it up again.
  window.addEventListener("pagehide", () => { front.set(false); });
  window.addEventListener("pageshow", () => { front.set(inFront()); });
}

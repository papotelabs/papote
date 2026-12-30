// Notifications on this device (Web Push), in a browser on a remote Papote: whether it can work
// here and why not, turning it on (the permission is asked only from the press) and off, a test,
// and keeping the browser's subscription and the server's in step:
//
// - At each connection ready: the status and the browser's subscription are read. It subscribes
//   again when the server's key is not the subscription's `applicationServerKey`, when the
//   browser's subscription vanished or changed (its endpoint's fingerprint, pushRecord.ts) while
//   the person had it on, or when `push.updatePrefs` says the id is no longer known; otherwise the
//   preferences are sent. Nothing when the person turned it off or the permission is gone.
// - `push.subscribe` answers a new id every time: the latest is kept, the one before passed as
//   `previous`.
// - A change of the preferences is sent after a short wait, the last one winning; every window
//   hears the change (the `storage` event), and the one that sends first records what it sent, so
//   the others send nothing more.
// - Every operation runs under one lock across the origin's windows (`deps.lock`): a turn-off
//   pressed during a resubscribe runs after it and ends off, and two tabs never subscribe at once.
//
// The wish and the id are kept in localStorage (pushRecord.ts), never the endpoint nor the keys,
// and nothing of them is logged. The page's wiring is pushLive.ts.

import type { PushOutcome } from "@bindings/PushOutcome";
import type { PushPrefs } from "@bindings/PushPrefs";
import type { PushRefusal } from "@bindings/PushRefusal";
import { createSignal } from "solid-js";
import { knownOf, pushRefusedOf, pushStatusOf, subscribedIdOf, testOutcomeOf, type PushMethods } from "../api/pushWire";
import { trailingRun } from "./charRuns";
import { NO_RECORD, type PushRecord, type RecordStore } from "./pushRecord";
import { deviceBlock, type DeviceBlock, type DeviceFacts } from "./pushSupport";

/** Where push stands on this device, as Settings › Notifications shows it. */
export type PushView =
  | { kind: "checking" }
  /** Not a remote Papote: the part is not shown. */
  | { kind: "absent" }
  /** The status could not be read: Try again. */
  | { kind: "error"; message: string }
  /** It cannot work here: why, on this device's side or the server's (`unavailable`: the server gave no reason this shell knows). */
  | { kind: "blocked"; why: DeviceBlock | PushRefusal | "unavailable" }
  | { kind: "off" }
  | { kind: "on" };

/** What a press is doing. */
export type PushBusy = "on" | "off" | "test" | null;

/** What the last press came to, shown under the buttons. */
export type PushNote =
  | { kind: "test"; outcome: PushOutcome }
  | { kind: "test-failed"; message: string }
  /** The permission prompt was closed without an answer. */
  | { kind: "dismissed" }
  /** The server refused the subscription. */
  | { kind: "refused"; why: PushRefusal; host?: string }
  | { kind: "failed"; message: string }
  /** Off here, but the server was not told. */
  | { kind: "off-untold" };

/** The browser's `PushSubscription`, as used here. */
export interface BrowserSub {
  endpoint: string;
  getKey(name: "p256dh" | "auth"): ArrayBuffer | null;
  options: { applicationServerKey: ArrayBuffer | null };
  unsubscribe(): Promise<boolean>;
}

/** The service worker's registration, as used here. */
export interface PushReg {
  getSubscription(): Promise<BrowserSub | null>;
  subscribe(applicationServerKey: Uint8Array): Promise<BrowserSub>;
  /** Closes the worker's notifications of these tags. */
  closeTagged(tags: readonly string[]): Promise<void>;
}

export interface PushDeps {
  call<M extends keyof PushMethods>(method: M, params: PushMethods[M]["params"]): Promise<unknown>;
  isReady(): boolean;
  facts(): DeviceFacts;
  /** The browser's prompt; called first thing in the press, before any wait. */
  requestPermission(): Promise<NotificationPermission>;
  /** Registers the worker (once) and answers it once active. */
  register(): Promise<PushReg>;
  /** The worker's registration if there is one, registering nothing. */
  existing(): Promise<PushReg | null>;
  store: RecordStore;
  prefs(): PushPrefs;
  fingerprint(endpoint: string): Promise<string>;
  /** Runs `fn` alone across the origin's windows. */
  lock<T>(fn: () => Promise<T>): Promise<T>;
  messageOf(error: unknown): string;
  setTimer(fn: () => void, ms: number): unknown;
  clearTimer(timer: unknown): void;
}

/** How long a change of the preferences waits for the next before it is sent. */
export const PREFS_WAIT_MS = 800;

/** `buf` as base64url without padding. */
export function base64url(buf: ArrayBuffer): string {
  let s = "";
  for (const b of new Uint8Array(buf)) s += String.fromCharCode(b);
  const text = btoa(s).replace(/\+/g, "-").replace(/\//g, "_");
  return text.slice(0, text.length - trailingRun(text, "="));
}

/** base64url (padded or not) as bytes. */
export function fromBase64url(text: string): Uint8Array {
  const plain = atob(text.replace(/-/g, "+").replace(/_/g, "/") + "===".slice((text.length + 3) % 4));
  return Uint8Array.from(plain, (c) => c.charCodeAt(0));
}

function sameBytes(a: ArrayBuffer | null, b: Uint8Array): boolean {
  if (a === null || a.byteLength !== b.length) return false;
  const x = new Uint8Array(a);
  return x.every((v, i) => v === b[i]);
}

class PushProblem extends Error {
  override name = "PushProblem";
}

export function createPush(deps: PushDeps) {
  const [view, setView] = createSignal<PushView>({ kind: "checking" });
  const [busy, setBusy] = createSignal<PushBusy>(null);
  const [note, setNote] = createSignal<PushNote | null>(null);
  let publicKey: string | null = null;
  let reg: Promise<PushReg> | null = null;
  let prefsTimer: unknown = null;

  const registration = (): Promise<PushReg> => {
    reg ??= deps.register().catch((e: unknown) => {
      reg = null;
      throw e;
    });
    return reg;
  };
  const read = (): PushRecord => deps.store.read();
  const showWish = () => { setView({ kind: read().on ? "on" : "off" }); };

  /** Subscribes `sub` on the server as the successor of `previous`; keeps the new id. */
  const saveSubscription = async (sub: BrowserSub, previous: string | null): Promise<void> => {
    const p256dh = sub.getKey("p256dh");
    const auth = sub.getKey("auth");
    if (p256dh === null || auth === null) throw new PushProblem("this browser's subscription has no keys");
    const prefs = deps.prefs();
    const params = { endpoint: sub.endpoint, p256dh: base64url(p256dh), auth: base64url(auth), prefs, ...(previous === null ? {} : { previous }) };
    const id = subscribedIdOf(await deps.call("push.subscribe", params));
    if (id === null) throw new PushProblem("the server's answer did not read");
    // The wish as it stands now: a turn-off pressed meanwhile waits on the lock and removes this id.
    deps.store.write({ on: read().on, id, ep: await deps.fingerprint(sub.endpoint), sent: JSON.stringify(prefs) });
  };

  /** Sends the preferences with the kept id; false when the server no longer knows it. */
  const sendPrefs = async (rec: PushRecord & { id: string }): Promise<boolean> => {
    const prefs = deps.prefs();
    const known = knownOf(await deps.call("push.updatePrefs", { id: rec.id, prefs }));
    if (known === false) return false;
    const now = read();
    if (now.id === rec.id) deps.store.write({ ...now, sent: JSON.stringify(prefs) });
    return true;
  };

  /** The person turned it off while the server could not be told: tells it now. */
  const dropUntold = async (rec: PushRecord): Promise<void> => {
    if (rec.id === null || !deps.isReady()) return;
    await deps.call("push.unsubscribe", { id: rec.id });
    if (!read().on) deps.store.write({ ...NO_RECORD });
  };

  /** Brings the browser's subscription and the server's in step with the wish; under the lock. */
  const syncLocked = async (fresh: boolean): Promise<void> => {
    const rec = read();
    if (!rec.on) {
      await dropUntold(rec);
      return;
    }
    if (deps.facts().permission !== "granted" || publicKey === null || !deps.isReady()) return;
    const r = await registration();
    const key = fromBase64url(publicKey);
    let sub = await r.getSubscription();
    if (sub !== null && !sameBytes(sub.options.applicationServerKey, key)) {
      // The server's key changed: a subscription made for the old one can no longer be pushed to.
      await sub.unsubscribe().catch(() => false);
      sub = null;
    }
    if (sub !== null && !fresh && rec.id !== null && rec.ep === (await deps.fingerprint(sub.endpoint))) {
      if (await sendPrefs({ ...rec, id: rec.id })) return;
    }
    sub ??= await r.subscribe(key);
    await saveSubscription(sub, rec.id);
  };

  /** At each connection ready: where push stands here, then the subscriptions in step. */
  const check = async (): Promise<void> => {
    if (!deps.isReady()) return;
    let status;
    try {
      status = pushStatusOf(await deps.call("push.status", {}));
      if (status === null) throw new PushProblem("the server's answer did not read");
    } catch (e) {
      setView({ kind: "error", message: deps.messageOf(e) });
      return;
    }
    if (!status.available) {
      setView(status.reason === "not-remote" ? { kind: "absent" } : { kind: "blocked", why: status.reason ?? "unavailable" });
      return;
    }
    const block = deviceBlock(deps.facts());
    if (block !== null) {
      setView({ kind: "blocked", why: block });
      return;
    }
    publicKey = status.publicKey ?? null;
    try {
      await registration();
    } catch (e) {
      setView({ kind: "error", message: deps.messageOf(e) });
      return;
    }
    showWish();
    await deps.lock(() => syncLocked(false)).catch(() => undefined);
    showWish();
  };

  /** What a failed turn-on leaves: off, and why. */
  const turnOnFailed = (e: unknown): void => {
    deps.store.write({ ...read(), on: false });
    const refused = pushRefusedOf(e);
    setNote(refused === null ? { kind: "failed", message: deps.messageOf(e) } : { kind: "refused", why: refused.reason, ...(refused.host === undefined ? {} : { host: refused.host }) });
  };

  /**
   * Turns push on, from the press: the permission is asked first, before any wait (Safari asks it
   * only inside the press), then the subscription is made under the lock.
   */
  const turnOn = async (): Promise<void> => {
    const asking = deps.facts().permission === "granted" ? Promise.resolve<NotificationPermission>("granted") : deps.requestPermission();
    setNote(null);
    setBusy("on");
    try {
      const answer = await asking;
      if (answer === "denied") {
        setView({ kind: "blocked", why: "blocked" });
        return;
      }
      if (answer !== "granted") {
        setNote({ kind: "dismissed" });
        return;
      }
      deps.store.write({ ...read(), on: true });
      await deps.lock(() => syncLocked(false));
      if (read().id === null) throw new PushProblem("the server could not be reached");
    } catch (e) {
      turnOnFailed(e);
    } finally {
      setBusy(null);
      if (view().kind === "on" || view().kind === "off") showWish();
    }
  };

  /** Turns push off: the wish at once, then, under the lock, the server's id and the browser's subscription. */
  const turnOff = async (): Promise<void> => {
    setNote(null);
    setBusy("off");
    deps.store.write({ ...read(), on: false });
    showWish();
    try {
      await deps.lock(async () => {
        const rec = read();
        if (rec.on) return; // turned on again meanwhile, in another window
        let told = true;
        if (rec.id !== null) {
          try {
            await deps.call("push.unsubscribe", { id: rec.id });
          } catch {
            told = false;
          }
        }
        try {
          await (await (await registration()).getSubscription())?.unsubscribe();
        } catch {
          // Gone already, or refused: the server drops it at its next push.
        }
        // Without its subscription the server's row answers "gone" at the next push, and goes.
        if (!read().on) deps.store.write({ ...NO_RECORD });
        if (!told) setNote({ kind: "off-untold" });
      });
    } finally {
      setBusy(null);
      showWish();
    }
  };

  /** Sends a test push to this device. */
  const test = async (): Promise<void> => {
    const id = read().id;
    setNote(null);
    if (id === null) {
      setNote({ kind: "test", outcome: "gone" });
      return;
    }
    setBusy("test");
    try {
      const outcome = testOutcomeOf(await deps.call("push.test", { id }));
      if (outcome === null) throw new PushProblem("the server's answer did not read");
      setNote({ kind: "test", outcome });
    } catch (e) {
      setNote({ kind: "test-failed", message: deps.messageOf(e) });
    } finally {
      setBusy(null);
    }
  };

  /** The preferences changed (here or in another window): sent after `PREFS_WAIT_MS`, the last change winning. */
  const prefsChanged = (): void => {
    if (prefsTimer !== null) deps.clearTimer(prefsTimer);
    prefsTimer = deps.setTimer(() => {
      prefsTimer = null;
      void deps
        .lock(async () => {
          const rec = read();
          if (!rec.on || rec.id === null || !deps.isReady()) return;
          if (rec.sent === JSON.stringify(deps.prefs())) return; // another window sent them
          if (!(await sendPrefs({ ...rec, id: rec.id }))) await syncLocked(true);
        })
        .catch(() => undefined);
    }, PREFS_WAIT_MS);
  };

  /** `push.front` for this device; nothing unless push is on here. */
  const front = (inFront: boolean): void => {
    const rec = read();
    if (!rec.on || rec.id === null || !deps.isReady() || view().kind !== "on") return;
    deps.call("push.front", { id: rec.id, front: inFront }).catch(() => undefined);
  };

  /** Sign-out: forgets the id and the wish, and drops the browser's subscription; never throws. */
  const forget = async (): Promise<void> => {
    deps.store.write({ ...NO_RECORD });
    try {
      await (await (await deps.existing())?.getSubscription())?.unsubscribe();
    } catch {
      // Best effort: the server removed the session's subscriptions already.
    }
  };

  /** Closes the worker's notifications of entries read elsewhere. */
  const withdraw = (tags: readonly string[]): void => {
    if (tags.length === 0 || reg === null) return;
    reg.then((r) => r.closeTagged(tags)).catch(() => undefined);
  };

  /** Another window changed the record: the wish shown follows. */
  const reread = (): void => {
    const kind = view().kind;
    if (kind === "on" || kind === "off") showWish();
  };

  /** Push will alert this device for what the page would show itself: the page shows nothing of its own. */
  const covers = (): boolean => view().kind === "on";

  return { view, busy, note, check, turnOn, turnOff, test, prefsChanged, front, forget, withdraw, reread, covers };
}

export type PushDevice = ReturnType<typeof createPush>;

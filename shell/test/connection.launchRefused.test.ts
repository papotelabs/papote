// What a remote backend's launch refusal does to the connection (api/connection.ts `launchRefused`),
// by kind, and how the refusal object is read (api/launchError.ts). Fake time: the timers are the
// connection's own, collected, and `Date` is faked for the waits.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { BLOCKED_WAIT_S, Connection, RETRY_NOW_GAP_MS, SLOW_RETRY_MS } from "../src/api/connection";
import { cnt } from "../src/api/connectionStrings";
import { LaunchRefused, MAX_RETRY_AFTER_S, parseLaunchRefusal, type LaunchRefusalKind } from "../src/api/launchError";
import { launchFailureText, type Launch } from "../src/api/launch";
import { FakeSocket, settle } from "./fakes";

const LAUNCH: Launch = { url: "wss://papote.example.com", token: "ab".repeat(32), remote: true };

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
});
afterEach(() => {
  vi.useRealTimers();
});

/** A connection whose launch answers from `answers`, in order, then `LAUNCH`; `asked` records each call's `retry`. */
function setup(answers: (() => Promise<Launch>)[]) {
  const sockets: FakeSocket[] = [];
  const timers: { fn: () => void; ms: number }[] = [];
  const asked: (boolean | undefined)[] = [];
  const connection = new Connection({
    getLaunch: (retry) => {
      asked.push(retry);
      return (answers.shift() ?? (() => Promise.resolve(LAUNCH)))();
    },
    openSocket: (url, protocols) => { const s = new FakeSocket(url, protocols); sockets.push(s); return s; },
    setTimer: (fn, ms) => { timers.push({ fn, ms }); return timers.length; },
    clearTimer: () => undefined,
  });
  /** Runs the waiting timer, as time passing would. */
  const fire = async (): Promise<void> => {
    timers.splice(0).forEach((t) => { t.fn(); });
    await settle();
  };
  return { connection, sockets, timers, asked, fire };
}

/** A rejection with something that is no `Error`, as the app's plain-string and object errors are. */
// eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors
const rejectWith = (reason: unknown): Promise<never> => Promise.reject(reason);

/** What `getLaunch` rejects with once it has read the app's object (api/launch.ts). */
const refuse = (kind: LaunchRefusalKind, retryAfterS?: number) => () => Promise.reject(new LaunchRefused(kind, `The app says ${kind}.`, retryAfterS));

describe("wrong-key", () => {
  it("stops retrying by itself, says the key was refused and offers the setting; Retry now asks again with retry set", async () => {
    const { connection, sockets, timers, asked } = setup([refuse("wrong-key")]);
    connection.start();
    await settle();
    expect(connection.status()).toMatchObject({ kind: "reconnecting", reason: cnt("key.wrong"), fix: "remote-backend" });
    expect(timers).toHaveLength(0);
    expect(sockets).toHaveLength(0);
    expect(asked).toEqual([undefined]);
    connection.retryNow();
    await settle();
    expect(asked).toEqual([undefined, true]);
    expect(sockets).toHaveLength(1);
    connection.stop();
  });

  it("stays parked after Retry now when the key is refused again, and the next press waits for the gap", async () => {
    const { connection, timers, asked } = setup([refuse("wrong-key"), refuse("wrong-key")]);
    connection.start();
    await settle();
    connection.retryNow();
    await settle();
    expect(connection.status()).toMatchObject({ fix: "remote-backend" });
    expect(timers).toHaveLength(0);
    connection.retryNow(); // too soon
    await settle();
    expect(asked).toHaveLength(2);
    vi.advanceTimersByTime(RETRY_NOW_GAP_MS);
    connection.retryNow();
    await settle();
    expect(asked).toHaveLength(3);
    connection.stop();
  });
});

describe("too-many", () => {
  it("waits retryAfterS, says until when, keeps Retry now off until then, and asks again after it", async () => {
    const { connection, sockets, timers, fire } = setup([refuse("too-many", 30)]);
    const start = Date.now();
    connection.start();
    await settle();
    expect(timers.map((t) => t.ms)).toEqual([30_000]);
    expect(connection.status()).toMatchObject({ kind: "reconnecting", reason: cnt("key.tooMany"), until: start + 30_000 });
    expect(connection.status()).not.toHaveProperty("fix");
    expect(connection.retryAt()).toBe(start + 30_000);
    connection.retryNow(); // refused: the wait runs
    await settle();
    expect(timers).toHaveLength(1);
    expect(sockets).toHaveLength(0);
    vi.advanceTimersByTime(30_000);
    await fire();
    expect(sockets).toHaveLength(1);
    connection.stop();
  });

  it("waits a minute when the server said no time", async () => {
    const { connection, timers } = setup([refuse("too-many")]);
    connection.start();
    await settle();
    expect(BLOCKED_WAIT_S).toBe(60);
    expect(timers.map((t) => t.ms)).toEqual([60_000]);
    connection.stop();
  });
});

describe("unreachable, broken and unexpected", () => {
  it("backs off as usual for an unreachable server: no key's setting, no sign-out, no slow pace", async () => {
    const { connection, timers, fire, sockets } = setup([refuse("unreachable"), refuse("unreachable")]);
    connection.start();
    await settle();
    expect(connection.status()).toMatchObject({ kind: "reconnecting", reason: "The app says unreachable." });
    expect(connection.status()).not.toHaveProperty("fix");
    expect(timers.map((t) => t.ms)).toEqual([300]);
    await fire();
    expect(timers.map((t) => t.ms)).toEqual([1000]);
    await fire();
    expect(sockets).toHaveLength(1);
    connection.stop();
  });

  it.each<LaunchRefusalKind>(["broken", "unexpected"])("shows the message of a %s answer and retries slowly", async (kind) => {
    const { connection, timers, fire, sockets } = setup([refuse(kind)]);
    connection.start();
    await settle();
    expect(connection.status()).toMatchObject({ kind: "reconnecting", reason: `The app says ${kind}.` });
    expect(connection.status()).not.toHaveProperty("fix");
    expect(timers.map((t) => t.ms)).toEqual([SLOW_RETRY_MS]);
    await fire();
    expect(sockets).toHaveLength(1);
    connection.stop();
  });

  it("keeps a plain-string error (the local sidecar's) on the usual backoff, with its words", async () => {
    const { connection, timers } = setup([() => rejectWith("The backend is restarting.")]);
    connection.start();
    await settle();
    expect(connection.status()).toMatchObject({ reason: "The backend is restarting." });
    expect(timers.map((t) => t.ms)).toEqual([300]);
    connection.stop();
  });

  it("treats an unknown shape as the generic failure, never as a refusal", async () => {
    const { connection, timers } = setup([() => rejectWith({ kind: "nonsense", message: "x" })]);
    connection.start();
    await settle();
    expect(connection.status()).toMatchObject({ kind: "reconnecting" });
    expect(timers.map((t) => t.ms)).toEqual([300]);
    connection.stop();
  });
});

describe("parseLaunchRefusal", () => {
  it("reads the five kinds with their message, and retryAfterS only with too-many", () => {
    for (const kind of ["wrong-key", "unreachable", "unexpected", "broken"]) {
      const r = parseLaunchRefusal({ kind, message: "m" });
      expect(r).toBeInstanceOf(LaunchRefused);
      expect(r).toMatchObject({ kind, message: "m" });
      expect(r?.retryAfterS).toBeUndefined();
    }
    expect(parseLaunchRefusal({ kind: "too-many", message: "m", retryAfterS: 12.2 })?.retryAfterS).toBe(13);
    expect(parseLaunchRefusal({ kind: "too-many", message: "m", retryAfterS: 0 })?.retryAfterS).toBe(1);
    expect(parseLaunchRefusal({ kind: "too-many", message: "m", retryAfterS: 1e9 })?.retryAfterS).toBe(MAX_RETRY_AFTER_S);
    expect(parseLaunchRefusal({ kind: "too-many", message: "m", retryAfterS: null })?.retryAfterS).toBeUndefined();
  });

  it("refuses every other shape", () => {
    const bad: unknown[] = [
      null, undefined, "wrong-key", 7, [], new Error("x"),
      {}, { kind: "wrong-key" }, { message: "m" }, { kind: 3, message: "m" }, { kind: "other", message: "m" },
      { kind: "wrong-key", message: 5 },
      { kind: "too-many", message: "m", retryAfterS: "30" },
      { kind: "too-many", message: "m", retryAfterS: -1 },
      { kind: "too-many", message: "m", retryAfterS: Number.NaN },
      { kind: "broken", message: "m", retryAfterS: 5 },
    ];
    for (const value of bad) expect(parseLaunchRefusal(value), JSON.stringify(value)).toBeNull();
  });

  it("gives launchFailureText the app's message, cleaned", () => {
    expect(launchFailureText(new LaunchRefused("broken", "  The setting\nis unusable "))).toBe("The setting is unusable.");
  });
});

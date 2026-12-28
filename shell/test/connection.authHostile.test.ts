// The connection's handling of a refused or ended session (api/connection.ts `onAuthLost`) when the
// other end is hostile or simply down. browserAuth.test.ts has the plain cases, and
// connection.blocked.test.ts an address the server blocked.

import { describe, expect, it, vi } from "vitest";
import { Connection, RETRY_NOW_GAP_MS, SLOW_RETRY_MS } from "../src/api/connection";
import { LaunchUnavailable } from "../src/api/launch";
import type { SessionProbe } from "../src/api/sessionProbe";
import { FakeSocket, settle } from "./fakes";

const TOKEN = "ab".repeat(32);
const LAUNCH = { url: "wss://papote.example.com", token: TOKEN };
/** More rounds than the old rule (three sockets in a row) waited for. */
const ROUNDS = 4;

function setup(over: { getLaunch?: () => Promise<typeof LAUNCH>; withAuth?: boolean; probe?: SessionProbe } = {}) {
  const sockets: FakeSocket[] = [];
  const timers: (() => void)[] = [];
  const delays: number[] = [];
  const lost = vi.fn();
  const probed = vi.fn(() => Promise.resolve(over.probe ?? "refused"));
  const connection = new Connection({
    getLaunch: over.getLaunch ?? (() => Promise.resolve(LAUNCH)),
    openSocket: (url, protocols) => { const s = new FakeSocket(url, protocols); sockets.push(s); return s; },
    setTimer: (fn, ms) => { timers.push(fn); delays.push(ms); return timers.length; },
    clearTimer: () => undefined,
    probeSession: probed,
    ...(over.withAuth === false ? {} : { onAuthLost: lost }),
  });
  /** One round: the socket is opened, then the network drops it before it opens; what follows (a probe) settles and the retry timer fires. */
  const failRound = async (): Promise<void> => {
    await settle();
    sockets.at(-1)?.drop();
    await settle();
    for (const fn of timers.splice(0)) fn();
  };
  return { connection, sockets, timers, delays, lost, probed, failRound };
}

describe("a session the server did not refuse", () => {
  // A browser gives a failed handshake no status, so each socket closed before it opened makes the
  // connection ask the server: only a 401 signs out; an outage (200, no answer) keeps the session.
  it.each<SessionProbe>(["valid", "unknown"])("keeps the session through an outage (probe: %s) and keeps reconnecting", async (probe) => {
    const { connection, sockets, lost, probed, failRound } = setup({ probe });
    connection.start();
    for (let i = 0; i < ROUNDS; i += 1) await failRound();
    await settle();
    expect(lost).not.toHaveBeenCalled();
    expect(sockets).toHaveLength(ROUNDS + 1);
    // One probe per socket that never opened, from the first.
    expect(probed).toHaveBeenCalledTimes(ROUNDS);
    expect(connection.status().kind).not.toBe("failed");
    connection.stop();
  });

  it("keeps the session when the probe itself throws", async () => {
    const { connection, sockets, lost, failRound } = setup({ probe: "valid" });
    (connection as unknown as { deps: { probeSession: () => Promise<never> } }).deps.probeSession = () => Promise.reject(new Error("offline"));
    connection.start();
    for (let i = 0; i < ROUNDS; i += 1) await failRound();
    await settle();
    expect(lost).not.toHaveBeenCalled();
    expect(sockets).toHaveLength(ROUNDS + 1);
    connection.stop();
  });

  it("keeps retrying this machine's own sidecar without onAuthLost, whatever the socket does (it may be starting)", async () => {
    const local = { url: "ws://127.0.0.1:7420", token: TOKEN };
    const { connection, sockets, failRound } = setup({ withAuth: false, getLaunch: () => Promise.resolve(local) });
    connection.start();
    for (let i = 0; i < ROUNDS + 2; i += 1) await failRound();
    await settle();
    expect(sockets.length).toBeGreaterThan(ROUNDS + 2);
    expect(connection.status().kind).not.toBe("failed");
    connection.stop();
  });

  it("asks launch again at once, once, when a remote backend's socket never opens (a dead session), then backs off as usual", async () => {
    const tunnel = { url: "wss://127.0.0.1:9", token: TOKEN, remote: true } as typeof LAUNCH;
    const getLaunch = vi.fn(() => Promise.resolve(tunnel));
    const { connection, sockets, timers, delays } = setup({ withAuth: false, getLaunch });
    connection.start();
    await settle();
    sockets[0]?.drop();
    await settle();
    // The first close: no wait, launch is asked again and a second socket opens.
    expect(timers).toHaveLength(0);
    expect(getLaunch).toHaveBeenCalledTimes(2);
    expect(sockets).toHaveLength(2);
    sockets[1]?.drop();
    await settle();
    // The second close in a row: the usual backoff, no key's setting offered.
    expect(timers).toHaveLength(1);
    expect(delays.at(-1)).toBeLessThan(SLOW_RETRY_MS);
    expect(connection.status()).toMatchObject({ kind: "reconnecting" });
    expect(connection.status()).not.toHaveProperty("fix");
    connection.stop();
  });

  it("asks launch again at once only for a remote backend: this machine's sidecar backs off at once", async () => {
    const { connection, sockets, timers } = setup({ withAuth: false, getLaunch: () => Promise.resolve({ url: "ws://127.0.0.1:7420", token: TOKEN }) });
    connection.start();
    await settle();
    sockets[0]?.drop();
    await settle();
    expect(timers).toHaveLength(1);
    expect(sockets).toHaveLength(1);
    connection.stop();
  });

  it("allows that one fresh ask again after a socket opened", async () => {
    const tunnel = { url: "wss://127.0.0.1:9", token: TOKEN, remote: true } as typeof LAUNCH;
    const { connection, sockets, timers } = setup({ withAuth: false, getLaunch: () => Promise.resolve(tunnel) });
    connection.start();
    await settle();
    sockets[0]?.drop();
    await settle();
    sockets[1]?.open();
    sockets[1]?.drop();
    await settle();
    // It had opened: that close is an ordinary loss with its backoff; the timer fires and a third socket never opens.
    for (const fn of timers.splice(0)) fn();
    await settle();
    sockets.at(-1)?.drop();
    await settle();
    expect(sockets.length).toBeGreaterThan(3);
    expect(timers).toHaveLength(0);
    connection.stop();
  });

  it("retries at once on retryNow(), and does nothing when no retry waits", async () => {
    const { connection, sockets, timers } = setup({ withAuth: false, getLaunch: () => Promise.resolve({ url: "ws://127.0.0.1:7420", token: TOKEN }) });
    connection.start();
    await settle();
    sockets[0]?.drop(); // the next attempt now waits
    const count = sockets.length;
    expect(timers).toHaveLength(1);
    connection.retryNow();
    await settle();
    expect(sockets).toHaveLength(count + 1);
    connection.retryNow(); // the socket is opening: no timer waits
    await settle();
    expect(sockets).toHaveLength(count + 1);
    timers.length = 0;
    connection.stop();
    connection.retryNow();
    await settle();
    expect(sockets).toHaveLength(count + 1);
  });

  it("lets 'Retry now' through once per RETRY_NOW_GAP_MS, whatever the state", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    try {
      const { connection, sockets } = setup({ withAuth: false, getLaunch: () => Promise.resolve({ url: "ws://127.0.0.1:7420", token: TOKEN }) });
      connection.start();
      await settle();
      sockets[0]?.drop();
      connection.retryNow();
      await settle();
      expect(sockets).toHaveLength(2);
      expect(connection.retryAt()).toBe(Date.now() + RETRY_NOW_GAP_MS);
      sockets[1]?.drop(); // another retry waits, but the press is too soon
      connection.retryNow();
      await settle();
      expect(sockets).toHaveLength(2);
      vi.advanceTimersByTime(RETRY_NOW_GAP_MS);
      connection.retryNow();
      await settle();
      expect(sockets).toHaveLength(3);
      connection.stop();
      expect(connection.retryAt()).toBe(0);
    } finally {
      vi.useRealTimers();
    }
  });

  it("signs out after the first socket that never opened when the server says the session is dead, in each run", async () => {
    const { connection, sockets, timers, failRound, lost, probed } = setup({ probe: "valid" });
    connection.start();
    await failRound();
    expect(probed).toHaveBeenCalledOnce();
    expect(lost).not.toHaveBeenCalled();
    connection.stop();
    timers.length = 0; // the fake clock cannot cancel the retry stop() cancelled
    probed.mockImplementation(() => Promise.resolve("refused"));
    connection.start();
    const before = sockets.length;
    await failRound();
    await settle();
    // One socket, one probe: a dead session costs the address two failed credentials, not four.
    expect(sockets).toHaveLength(before + 1);
    expect(probed).toHaveBeenCalledTimes(2);
    expect(lost).toHaveBeenCalledOnce();
    expect(connection.status()).toMatchObject({ kind: "failed" });
  });

  it("does not call onAuthLost for a launch refused for another reason (a hostile address), and opens no socket", async () => {
    const { connection, lost, sockets } = setup({ getLaunch: () => Promise.reject(new LaunchUnavailable("Refused: ws:// to a host that is not this machine sends the key in clear. Use wss://.")) });
    connection.start();
    await settle();
    expect(lost).not.toHaveBeenCalled();
    expect(sockets).toEqual([]);
    expect(connection.status()).toMatchObject({ kind: "failed" });
  });

  it("calls onAuthLost once, and a socket dropping late after it opens nothing more", async () => {
    const { connection, sockets, timers, lost, failRound } = setup();
    connection.start();
    await failRound();
    await settle();
    expect(lost).toHaveBeenCalledOnce();
    const count = sockets.length;
    sockets.at(-1)?.drop();
    sockets[0]?.drop();
    for (const fn of timers.splice(0)) fn();
    await settle();
    expect(lost).toHaveBeenCalledOnce();
    expect(sockets).toHaveLength(count);
  });

  it("does not take a close after stop() as a refusal: nothing is probed", async () => {
    const { connection, sockets, lost, probed } = setup();
    connection.start();
    await settle();
    connection.stop();
    for (let i = 0; i < ROUNDS; i += 1) sockets[0]?.drop();
    await settle();
    expect(probed).not.toHaveBeenCalled();
    expect(lost).not.toHaveBeenCalled();
  });

  it("drops the answer of a probe that a stop() overtook: no sign-out, no retry", async () => {
    const { connection, sockets, timers, lost, probed } = setup();
    let answer: (verdict: SessionProbe) => void = () => undefined;
    probed.mockImplementation(() => new Promise<SessionProbe>((resolve) => { answer = resolve; }));
    connection.start();
    await settle();
    sockets[0]?.drop();
    await settle();
    expect(probed).toHaveBeenCalledOnce();
    connection.stop();
    answer("refused");
    await settle();
    expect(lost).not.toHaveBeenCalled();
    expect(timers).toHaveLength(0);
    expect(connection.status()).toEqual({ kind: "stopped" });
  });

  it("takes a socket that opened and then dropped as an ordinary loss: no probe, no sign-out", async () => {
    const { connection, sockets, timers, lost, probed } = setup();
    connection.start();
    await settle();
    sockets[0]?.open();
    sockets[0]?.drop();
    await settle();
    expect(probed).not.toHaveBeenCalled();
    expect(lost).not.toHaveBeenCalled();
    // The usual backoff runs, and its timer opens the next socket.
    expect(connection.status()).toMatchObject({ kind: "reconnecting", attempt: 1 });
    for (const fn of timers.splice(0)) fn();
    await settle();
    expect(sockets).toHaveLength(2);
    expect(probed).not.toHaveBeenCalled();
    connection.stop();
  });
});

describe("what the socket is opened with", () => {
  it("opens the launch's address as given, with the token only as a subprotocol, never in the URL", async () => {
    const { connection, sockets } = setup();
    connection.start();
    await settle();
    expect(sockets[0]?.url).toBe("wss://papote.example.com");
    expect(sockets[0]?.url).not.toContain(TOKEN);
    expect(sockets[0]?.protocols).toEqual(["papote.v1", `token.${TOKEN}`]);
    connection.stop();
  });

  it("shows no token in the failure it reports when a launch is refused", async () => {
    const { connection } = setup({ getLaunch: () => Promise.reject(new LaunchUnavailable("The app gave no valid address and token.")) });
    connection.start();
    await settle();
    expect(JSON.stringify(connection.status())).not.toContain(TOKEN);
  });
});

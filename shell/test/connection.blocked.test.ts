// A browser tab whose session died on an address the server blocked (api/connection.ts,
// api/sessionProbe.ts): the probe's 429 opens no socket until the server's wait is over, and a new
// probe decides. Every wrong credential sent meanwhile, a socket's included, would count against
// the address and double the block. Fake time: the timers are the connection's own (`setTimeout`).

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { BLOCKED_MARGIN_MS, BLOCKED_WAIT_S, Connection } from "../src/api/connection";
import { cnt } from "../src/api/connectionStrings";
import type { SessionProbe } from "../src/api/sessionProbe";
import { FakeSocket, settle } from "./fakes";

const LAUNCH = { url: "wss://papote.example.com", token: "ab".repeat(32) };

beforeEach(() => {
  vi.useFakeTimers();
});
afterEach(() => {
  vi.useRealTimers();
});

/** A browser-mode connection whose probe answers from `verdicts`, in order, then `valid`. */
function setup(verdicts: SessionProbe[]) {
  const sockets: FakeSocket[] = [];
  const lost = vi.fn();
  const probed = vi.fn(() => Promise.resolve(verdicts.shift() ?? "valid"));
  const connection = new Connection({
    getLaunch: () => Promise.resolve(LAUNCH),
    openSocket: (url, protocols) => { const s = new FakeSocket(url, protocols); sockets.push(s); return s; },
    probeSession: probed,
    onAuthLost: lost,
  });
  /** Starts, and lets the first socket close before it opens: the probe follows. */
  const startAndFail = async (): Promise<void> => {
    connection.start();
    await settle();
    sockets[0]?.drop();
    await settle();
  };
  return { connection, sockets, lost, probed, startAndFail };
}

const blocked = (retryAfterS?: number): SessionProbe => (retryAfterS === undefined ? { blocked: true } : { blocked: true, retryAfterS });

describe("a dead session on a blocked address", () => {
  it("opens no socket round after round under 429, probes once per wait, and signs out on the 401 that ends it", async () => {
    const { connection, sockets, lost, probed, startAndFail } = setup([blocked(30), blocked(60), blocked(), "refused"]);
    const start = Date.now();
    await startAndFail();
    // Round 1: the server's wait and a second of margin, said in the status; "Retry now" is off meanwhile.
    const first = 30_000 + BLOCKED_MARGIN_MS;
    expect(probed).toHaveBeenCalledOnce();
    expect(connection.status()).toMatchObject({ kind: "reconnecting", reason: cnt("key.tooMany"), until: start + first });
    expect(connection.retryAt()).toBe(start + first);
    connection.retryNow();
    await vi.advanceTimersByTimeAsync(first - 1);
    expect(probed).toHaveBeenCalledOnce();
    expect(sockets).toHaveLength(1);
    // Round 2: the wait is over, the probe comes before any socket, and the block doubled.
    await vi.advanceTimersByTimeAsync(1);
    expect(probed).toHaveBeenCalledTimes(2);
    expect(sockets).toHaveLength(1);
    const second = 60_000 + BLOCKED_MARGIN_MS;
    expect(connection.status()).toMatchObject({ kind: "reconnecting", until: start + first + second });
    await vi.advanceTimersByTimeAsync(second - 1);
    expect(probed).toHaveBeenCalledTimes(2);
    // Round 3: a 429 that says no time waits the default.
    await vi.advanceTimersByTimeAsync(1);
    expect(probed).toHaveBeenCalledTimes(3);
    const third = BLOCKED_WAIT_S * 1000 + BLOCKED_MARGIN_MS;
    expect(connection.status()).toMatchObject({ kind: "reconnecting", until: start + first + second + third });
    expect(lost).not.toHaveBeenCalled();
    // Round 4: the block is over and the server says what the session is: signed out, with one socket ever opened.
    await vi.advanceTimersByTimeAsync(third);
    expect(probed).toHaveBeenCalledTimes(4);
    expect(lost).toHaveBeenCalledOnce();
    expect(connection.status()).toEqual({ kind: "failed", reason: cnt("session.refused") });
    await vi.advanceTimersByTimeAsync(10 * third);
    expect(probed).toHaveBeenCalledTimes(4);
    expect(sockets).toHaveLength(1);
  });

  it("opens the socket again after the wait when the session is still good, and then probes first no more", async () => {
    const { connection, sockets, lost, probed, startAndFail } = setup([blocked(5), "valid"]);
    await startAndFail();
    await vi.advanceTimersByTimeAsync(5000 + BLOCKED_MARGIN_MS);
    expect(probed).toHaveBeenCalledTimes(2);
    expect(sockets).toHaveLength(2);
    expect(lost).not.toHaveBeenCalled();
    // That socket opens, then drops: an ordinary loss, retried with a socket and no probe before it.
    sockets[1]?.open();
    sockets[1]?.drop();
    await vi.advanceTimersToNextTimerAsync();
    expect(sockets).toHaveLength(3);
    expect(probed).toHaveBeenCalledTimes(2);
    connection.stop();
  });

  it("keeps probing through an outage after the wait: no socket, and never a sign-out", async () => {
    const { connection, sockets, lost, probed, startAndFail } = setup([blocked(5), "unknown", "unknown", "valid"]);
    await startAndFail();
    await vi.advanceTimersByTimeAsync(5000 + BLOCKED_MARGIN_MS);
    expect(probed).toHaveBeenCalledTimes(2);
    expect(sockets).toHaveLength(1);
    expect(connection.status()).toMatchObject({ kind: "reconnecting", reason: cnt("retry.refused") });
    expect(connection.status()).not.toHaveProperty("until");
    // Each backoff ends in a probe, never in a socket.
    await vi.advanceTimersToNextTimerAsync();
    expect(probed).toHaveBeenCalledTimes(3);
    expect(sockets).toHaveLength(1);
    // The server answers again and the session is good: only now does a socket open.
    await vi.advanceTimersToNextTimerAsync();
    expect(probed).toHaveBeenCalledTimes(4);
    expect(sockets).toHaveLength(2);
    expect(lost).not.toHaveBeenCalled();
    connection.stop();
  });

  it("probes before the socket on 'Retry now' too, once the wait is over", async () => {
    const { connection, sockets, probed, startAndFail } = setup([blocked(5), "unknown", blocked(5)]);
    await startAndFail();
    await vi.advanceTimersByTimeAsync(5000 + BLOCKED_MARGIN_MS);
    // An outage: the next probe waits for its backoff, and the person presses "Retry now".
    expect(probed).toHaveBeenCalledTimes(2);
    connection.retryNow();
    await settle();
    expect(probed).toHaveBeenCalledTimes(3);
    expect(sockets).toHaveLength(1);
    expect(connection.status()).toMatchObject({ kind: "reconnecting", reason: cnt("key.tooMany") });
    connection.stop();
  });

  it("ends the wait at stop(): nothing probes or opens after it", async () => {
    const { connection, sockets, lost, probed, startAndFail } = setup([blocked(30), "refused"]);
    await startAndFail();
    connection.stop();
    await vi.advanceTimersByTimeAsync(120_000);
    expect(probed).toHaveBeenCalledOnce();
    expect(sockets).toHaveLength(1);
    expect(lost).not.toHaveBeenCalled();
    expect(connection.status()).toEqual({ kind: "stopped" });
    expect(connection.retryAt()).toBe(0);
  });
});

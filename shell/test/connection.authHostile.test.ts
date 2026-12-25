// The connection's handling of a refused or ended session (api/connection.ts `onAuthLost`) when the
// other end is hostile or simply down. browserAuth.test.ts has the plain cases.

import { describe, expect, it, vi } from "vitest";
import { Connection, REFUSED_AFTER, SLOW_RETRY_MS } from "../src/api/connection";
import { cnt } from "../src/api/connectionStrings";
import { LaunchUnavailable } from "../src/api/launch";
import type { SessionProbe } from "../src/api/sessionProbe";
import { FakeSocket, settle } from "./fakes";

const TOKEN = "ab".repeat(32);
const LAUNCH = { url: "wss://papote.example.com", token: TOKEN };

function setup(over: { getLaunch?: () => Promise<typeof LAUNCH>; withAuth?: boolean; probe?: SessionProbe } = {}) {
  const sockets: FakeSocket[] = [];
  const timers: (() => void)[] = [];
  const delays: number[] = [];
  const lost = vi.fn();
  const connection = new Connection({
    getLaunch: over.getLaunch ?? (() => Promise.resolve(LAUNCH)),
    openSocket: (url, protocols) => { const s = new FakeSocket(url, protocols); sockets.push(s); return s; },
    setTimer: (fn, ms) => { timers.push(fn); delays.push(ms); return timers.length; },
    clearTimer: () => undefined,
    probeSession: () => Promise.resolve(over.probe ?? "refused"),
    ...(over.withAuth === false ? {} : { onAuthLost: lost }),
  });
  /** One round: the socket is opened, then the network drops it before it opens; the retry timer fires. */
  const failRound = async (): Promise<void> => {
    await settle();
    sockets.at(-1)?.drop();
    for (const fn of timers.splice(0)) fn();
  };
  return { connection, sockets, timers, delays, lost, failRound };
}

describe("a session the server did not refuse", () => {
  // A browser gives a failed handshake no status, so REFUSED_AFTER closes before open make the
  // connection ask the server: only a 401 signs out; an outage (200, 429, no answer) keeps the session.
  it.each<SessionProbe>(["valid", "unknown"])("keeps the session through an outage (probe: %s) and keeps reconnecting", async (probe) => {
    const { connection, sockets, lost, failRound } = setup({ probe });
    connection.start();
    for (let i = 0; i < REFUSED_AFTER + 1; i += 1) await failRound();
    await settle();
    expect(lost).not.toHaveBeenCalled();
    expect(sockets.length).toBeGreaterThan(REFUSED_AFTER);
    expect(connection.status().kind).not.toBe("failed");
    connection.stop();
  });

  it("keeps the session when the probe itself throws", async () => {
    const { connection, lost, failRound } = setup({ probe: "valid" });
    (connection as unknown as { deps: { probeSession: () => Promise<never> } }).deps.probeSession = () => Promise.reject(new Error("offline"));
    connection.start();
    for (let i = 0; i < REFUSED_AFTER + 1; i += 1) await failRound();
    await settle();
    expect(lost).not.toHaveBeenCalled();
    connection.stop();
  });

  it("keeps retrying this machine's own sidecar without onAuthLost, whatever the socket does (it may be starting)", async () => {
    const local = { url: "ws://127.0.0.1:7420", token: TOKEN };
    const { connection, sockets, failRound } = setup({ withAuth: false, getLaunch: () => Promise.resolve(local) });
    connection.start();
    for (let i = 0; i < REFUSED_AFTER + 3; i += 1) await failRound();
    await settle();
    expect(sockets.length).toBeGreaterThan(REFUSED_AFTER + 3);
    expect(connection.status().kind).not.toBe("failed");
    connection.stop();
  });

  it("treats a loopback address the app says is a remote backend (an SSH tunnel) as remote: slow retries, the key's setting", async () => {
    const tunnel = { url: "wss://127.0.0.1:9", token: TOKEN, remote: true } as typeof LAUNCH;
    const { connection, delays, failRound } = setup({ withAuth: false, getLaunch: () => Promise.resolve(tunnel) });
    connection.start();
    for (let i = 0; i < REFUSED_AFTER; i += 1) await failRound();
    await settle();
    expect(connection.status()).toMatchObject({ kind: "reconnecting", reason: cnt("key.refused"), fix: "remote-backend" });
    expect(delays.at(-1)).toBe(SLOW_RETRY_MS);
    connection.stop();
  });

  it("keeps retrying a remote backend that refuses the desktop app's key, slowly, and offers the key's setting", async () => {
    const { connection, sockets, timers, delays, lost, failRound } = setup({ withAuth: false });
    connection.start();
    for (let i = 0; i < REFUSED_AFTER; i += 1) await failRound();
    await settle();
    // The banner's words and the setting that may mend it; one attempt every 20 s from now on.
    expect(connection.status()).toMatchObject({ kind: "reconnecting", reason: cnt("key.refused"), fix: "remote-backend" });
    expect(delays.at(-1)).toBe(SLOW_RETRY_MS);
    expect(SLOW_RETRY_MS).toBe(20000);
    for (let round = 0; round < 3; round += 1) {
      const count = sockets.length;
      await failRound();
      await settle();
      expect(sockets).toHaveLength(count + 1);
      expect(delays.at(-1)).toBe(SLOW_RETRY_MS);
      expect(connection.status()).toMatchObject({ kind: "reconnecting", fix: "remote-backend" });
    }
    expect(timers).toHaveLength(0);
    expect(lost).not.toHaveBeenCalled();
    connection.stop();
  });

  it("retries at once on retryNow(), and does nothing when no retry waits", async () => {
    const { connection, sockets, timers, failRound } = setup({ withAuth: false });
    connection.start();
    for (let i = 0; i < REFUSED_AFTER; i += 1) await failRound();
    await settle();
    sockets.at(-1)?.drop(); // the next attempt now waits for its 20 s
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

  it("recovers when the server comes back: a socket that opens ends the slow pace and the banner", async () => {
    const { connection, sockets, delays, failRound } = setup({ withAuth: false });
    connection.start();
    for (let i = 0; i < REFUSED_AFTER; i += 1) await failRound();
    await settle();
    expect(connection.status()).toMatchObject({ fix: "remote-backend" });
    await settle();
    sockets.at(-1)?.open();
    sockets.at(-1)?.drop();
    await settle();
    expect(connection.status()).toMatchObject({ kind: "reconnecting" });
    expect(connection.status()).not.toHaveProperty("fix");
    expect(delays.at(-1)).not.toBe(SLOW_RETRY_MS);
    // Closes before opening count from zero again.
    for (let i = 0; i < REFUSED_AFTER - 1; i += 1) await failRound();
    expect(connection.status()).not.toHaveProperty("fix");
    connection.stop();
  });

  it("counts refusals from zero after stop(), not from the closes before it", async () => {
    const { connection, timers, failRound } = setup({ withAuth: false });
    connection.start();
    for (let i = 0; i < REFUSED_AFTER - 1; i += 1) await failRound();
    connection.stop();
    timers.length = 0; // the fake clock cannot cancel the retry stop() cancelled
    connection.start();
    for (let i = 0; i < REFUSED_AFTER - 1; i += 1) await failRound();
    expect(connection.status()).not.toHaveProperty("fix");
    await failRound();
    await settle();
    expect(connection.status()).toMatchObject({ kind: "reconnecting", fix: "remote-backend" });
    connection.stop();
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
    for (let i = 0; i < REFUSED_AFTER; i += 1) await failRound();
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

  it("does not count a close after stop() as a refusal", async () => {
    const { connection, sockets, lost } = setup();
    connection.start();
    await settle();
    connection.stop();
    for (let i = 0; i < REFUSED_AFTER + 2; i += 1) sockets[0]?.drop();
    expect(lost).not.toHaveBeenCalled();
  });

  it("starts counting again after a socket opened: the refusal needs closes in a row", async () => {
    const { connection, sockets, lost, failRound } = setup();
    connection.start();
    for (let i = 0; i < REFUSED_AFTER - 1; i += 1) await failRound();
    await settle();
    sockets.at(-1)?.open();
    sockets.at(-1)?.drop();
    for (let i = 0; i < REFUSED_AFTER - 1; i += 1) await failRound();
    expect(lost).not.toHaveBeenCalled();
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

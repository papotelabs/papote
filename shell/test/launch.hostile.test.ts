// What the app hands the shell (`window.__PAPOTE_LAUNCH__`), when it is wrong, and the failure
// text the banner shows, when it is hostile.

import { afterEach, describe, expect, it, vi } from "vitest";
import { Connection } from "../src/api/connection";
import { LaunchUnavailable, getLaunch, launchFailureText, takeLaunchSeam, type Launch } from "../src/api/launch";
import { settle } from "./fakes";

const TOKEN = "0123456789abcdef".repeat(2);

/** The app's hook on `window`, taken as launch.ts takes it at boot. */
function withApp(launch: () => Promise<unknown>) {
  vi.stubGlobal("window", { __PAPOTE_LAUNCH__: launch });
  takeLaunchSeam();
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("getLaunch from the app", () => {
  it("takes a valid port and token, 32 to 128 lowercase hex characters", async () => {
    for (const launch of [
      { port: 1, token: TOKEN },
      { port: 65535, token: "f".repeat(128) },
      { port: 4100, token: TOKEN, extra: "ignored" },
    ]) {
      withApp(() => Promise.resolve(launch));
      // An older app's `{ port, token }` is `ws://127.0.0.1:<port>`; extra fields are dropped.
      await expect(getLaunch()).resolves.toEqual({ url: `ws://127.0.0.1:${launch.port}`, token: launch.token });
    }
  });

  it("refuses a port that is not one", async () => {
    for (const port of [0, -1, 1.5, 65536, 70000, Number.NaN, Number.POSITIVE_INFINITY, "4100", null, undefined]) {
      withApp(() => Promise.resolve({ port, token: TOKEN }));
      await expect(getLaunch(), String(port)).rejects.toBeInstanceOf(LaunchUnavailable);
    }
  });

  it("refuses a token that is not lowercase hex of the right length", async () => {
    for (const token of [
      "", "a".repeat(31), "a".repeat(129), TOKEN.toUpperCase(), `${TOKEN}\n`, `${TOKEN} `,
      `token.${TOKEN}`, `${TOKEN.slice(0, 31)}g`, `${TOKEN}\r\nX-Evil: 1`, 12345, null,
    ]) {
      withApp(() => Promise.resolve({ port: 4100, token }));
      await expect(getLaunch(), JSON.stringify(token)).rejects.toBeInstanceOf(LaunchUnavailable);
    }
  });

  it("refuses nothing, null, an array or a string", async () => {
    for (const value of [undefined, null, [], "4100", 4100]) {
      withApp(() => Promise.resolve(value));
      await expect(getLaunch()).rejects.toBeInstanceOf(LaunchUnavailable);
    }
  });

  it("never names the token in its refusal", async () => {
    const bad = "Z".repeat(40);
    withApp(() => Promise.resolve({ port: 4100, token: bad }));
    const error = await getLaunch().catch((e: unknown) => e);
    expect(error).toBeInstanceOf(LaunchUnavailable);
    expect((error as Error).message).not.toContain(bad);
  });

  it("passes the app's own rejection on, for the connection to retry", async () => {
    // eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors
    withApp(() => Promise.reject("The backend is restarting."));
    const error = await getLaunch().catch((e: unknown) => e);
    expect(error).toBe("The backend is restarting.");
    expect(error).not.toBeInstanceOf(LaunchUnavailable);
  });
});

describe("Connection with a bad launch", () => {
  it("fails for good, opening no socket, when the app gives no valid port", async () => {
    withApp(() => Promise.resolve({ port: 99999, token: TOKEN }));
    const opened: string[] = [];
    const timers: (() => void)[] = [];
    const connection = new Connection({
      getLaunch,
      openSocket: (url) => { opened.push(url); throw new Error("must not open"); },
      setTimer: (fn) => timers.push(fn),
      clearTimer: () => undefined,
    });
    connection.start();
    await settle();
    expect(connection.status()).toEqual({ kind: "failed", reason: "The app gave no valid address and token." });
    expect(opened).toEqual([]);
    expect(timers).toEqual([]);
  });

  it("shows an app's thrown object as words, and keeps retrying", async () => {
    let calls = 0;
    const timers: (() => void)[] = [];
    const connection = new Connection({
      getLaunch: () => {
        calls += 1;
        // eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors
        return Promise.reject({ message: "sidecar\u0000 crashed\n\n<b>twice</b>" });
      },
      openSocket: () => { throw new Error("must not open"); },
      setTimer: (fn) => timers.push(fn),
      clearTimer: () => undefined,
    });
    connection.start();
    await settle();
    expect(connection.status()).toMatchObject({ kind: "reconnecting", reason: "sidecar crashed <b>twice</b>." });
    for (const fn of timers.splice(0)) fn();
    await settle();
    expect(calls).toBe(2);
    connection.stop();
  });

  it("does not fail a later start for a launch refused before a stop", async () => {
    let reject: (e: unknown) => void = () => undefined;
    let resolve: (l: Launch) => void = () => undefined;
    let calls = 0;
    const connection = new Connection({
      getLaunch: () => new Promise<Launch>((res, rej) => {
        calls += 1;
        if (calls === 1) reject = rej;
        else resolve = res;
      }),
      openSocket: () => ({ send: () => undefined, close: () => undefined, onopen: null, onmessage: null, onclose: null, onerror: null }),
      setTimer: () => 0,
      clearTimer: () => undefined,
    });
    connection.start();
    connection.stop();
    connection.start();
    reject(new LaunchUnavailable("old"));
    resolve({ url: "ws://127.0.0.1:4100", token: TOKEN });
    await settle();
    expect(connection.status().kind).toBe("connecting");
  });
});

describe("launchFailureText: hostile text", () => {
  it("flattens every control character and runs of space", () => {
    expect(launchFailureText("a\u0000b\u0007c\u001bd\u007fe\t\tf\r\ng")).toBe("a b c d e f g.");
  });

  it("never cuts a character written as two units in half", () => {
    const text = launchFailureText(`${"x".repeat(298)}😀😀😀`);
    expect(text.length).toBeLessThanOrEqual(300);
    expect(text.endsWith("…")).toBe(true);
    expect(/[\uD800-\uDBFF](?![\uDC00-\uDFFF])/.test(text)).toBe(false);
    expect(/(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]/.test(text)).toBe(false);
  });

  it("reads an object's message only when it is text, and an Error's empty message as nothing", () => {
    const generic = "The backend's address could not be read.";
    expect(launchFailureText({ message: { toString: () => "x" } })).toBe(generic);
    expect(launchFailureText(new Error(""))).toBe(generic);
    expect(launchFailureText(null)).toBe(generic);
    expect(launchFailureText(42)).toBe(generic);
    expect(launchFailureText(Symbol("s"))).toBe(generic);
  });

  it("keeps a sentence's own end, and a huge text cut to the banner", () => {
    expect(launchFailureText("Restarting…")).toBe("Restarting…");
    expect(launchFailureText("Why?")).toBe("Why?");
    expect(launchFailureText("y".repeat(10_000_000))).toHaveLength(300);
  });
});

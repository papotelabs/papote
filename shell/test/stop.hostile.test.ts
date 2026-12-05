// Stop pressed twice, after the turn ended, on a lost connection, or while the backend stays
// busy; and the default wait between tries, on fake timers.

import { afterEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { STOP_RETRY_MS, canStop, stopTurn } from "../src/state/stop";

const failure = (code: number) => new RpcFailure({ code, message: String(code) });

afterEach(() => {
  vi.useRealTimers();
});

describe("stopTurn: edge cases", () => {
  it("answers both of a double Stop: the run once, then nothing running", async () => {
    let running: string | null = "r_1";
    const request = () => {
      const stopped = running;
      running = null;
      return Promise.resolve({ stopped });
    };
    const [a, b] = await Promise.all([stopTurn("c_1", { request }), stopTurn("c_1", { request })]);
    expect([a, b]).toEqual([{ stopped: "r_1" }, { stopped: null }]);
  });

  it("treats Stop after the turn ended as no error", async () => {
    await expect(stopTurn("c_1", { request: () => Promise.resolve({ stopped: null }) })).resolves.toEqual({ stopped: null });
  });

  it("never retries a lost connection, a conflict, or a non-RpcFailure", async () => {
    for (const error of [failure(codes.disconnected), failure(codes.conflict), failure(codes.internal), new TypeError("x"), "text"]) {
      let calls = 0;
      const waits: number[] = [];
      await expect(stopTurn("c_1", {
        request: () => {
          calls += 1;
          // eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors
          return Promise.reject(error);
        },
        wait: (ms) => { waits.push(ms); return Promise.resolve(); },
      })).rejects.toBe(error);
      expect(calls).toBe(1);
      expect(waits).toEqual([]);
    }
  });

  it("stops retrying at the first answer that is not busy", async () => {
    const answers = [failure(codes.busy), failure(codes.notFound)];
    let calls = 0;
    await expect(stopTurn("c_1", {
      request: () => Promise.reject(answers[calls++] ?? new Error("too many")),
      wait: () => Promise.resolve(),
    })).rejects.toMatchObject({ code: codes.notFound });
    expect(calls).toBe(2);
  });

  it("passes a failing wait on rather than retrying past it", async () => {
    let calls = 0;
    await expect(stopTurn("c_1", {
      request: () => { calls += 1; return Promise.reject(failure(codes.busy)); },
      wait: () => Promise.reject(new Error("unmounted")),
    })).rejects.toThrow("unmounted");
    expect(calls).toBe(1);
  });

  it("waits the listed delays with the default timer, and not less", async () => {
    vi.useFakeTimers();
    let calls = 0;
    const done = stopTurn("c_1", {
      request: () => (++calls <= STOP_RETRY_MS.length ? Promise.reject(failure(codes.busy)) : Promise.resolve({ stopped: "r_1" })),
    });
    let settled = false;
    void done.then(() => { settled = true; });
    await vi.advanceTimersByTimeAsync(0);
    expect(calls).toBe(1);
    for (const [i, ms] of STOP_RETRY_MS.entries()) {
      await vi.advanceTimersByTimeAsync(ms - 1);
      expect(calls).toBe(i + 1);
      await vi.advanceTimersByTimeAsync(1);
      expect(calls).toBe(i + 2);
    }
    await expect(done).resolves.toEqual({ stopped: "r_1" });
    expect(settled).toBe(true);
  });
});

describe("canStop: unexpected states", () => {
  it("hides Stop for a state it does not know", () => {
    for (const state of ["", "Working", "stopped", "__proto__"]) {
      expect(canStop(state as "working")).toBe(false);
    }
  });
});

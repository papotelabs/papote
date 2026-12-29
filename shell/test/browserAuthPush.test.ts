// @vitest-environment jsdom
// Sign out and push on this device (state/browserAuth.ts): a sign-out drops the browser's
// subscription and the kept id, after the connection stops and before the session ends, never held
// up by a failure or a hang; a session that expires keeps them.

import { afterEach, describe, expect, it, vi, type Mock } from "vitest";
import { PUSH_FORGET_MS, sessionLost, setPushForget, signOutAndReload, signOutEverywhereAndReload, type AuthPage } from "../src/state/browserAuth";

const ended = () => Promise.resolve("ended" as const);

function page(): AuthPage & { reload: Mock<() => void> } {
  const data = new Map<string, string>();
  return {
    reload: vi.fn<() => void>(),
    note: { getItem: (k) => data.get(k) ?? null, setItem: (k, v) => { data.set(k, v); }, removeItem: (k) => { data.delete(k); } },
  };
}

afterEach(() => {
  vi.useRealTimers();
  setPushForget(() => Promise.resolve());
});

describe("a sign-out and push on this device", () => {
  it("forgets push after the connection stops and before the session ends", async () => {
    const order: string[] = [];
    const p = page();
    p.reload.mockImplementation(() => { order.push("reload"); });
    await signOutAndReload(p, () => { order.push("end"); return ended(); }, () => { order.push("stop"); }, () => { order.push("forget"); return Promise.resolve(); });
    expect(order).toEqual(["stop", "forget", "end", "reload"]);
  });

  it("forgets what pushLive.ts registered, by default, on Sign out everywhere too", async () => {
    const forget = vi.fn(() => Promise.resolve());
    setPushForget(forget);
    await signOutAndReload(page(), ended, () => undefined);
    await signOutEverywhereAndReload(page(), ended, () => undefined);
    expect(forget).toHaveBeenCalledTimes(2);
  });

  it("is never held up by a failure", async () => {
    const p = page();
    const end = vi.fn(ended);
    await signOutAndReload(p, end, () => undefined, () => Promise.reject(new Error("no worker")));
    await signOutAndReload(p, end, () => undefined, () => { throw new Error("thrown at once"); });
    expect(end).toHaveBeenCalledTimes(2);
    expect(p.reload).toHaveBeenCalledTimes(2);
  });

  it("waits a hang out for a short while only", async () => {
    vi.useFakeTimers();
    const p = page();
    const end = vi.fn(ended);
    const leaving = signOutAndReload(p, end, () => undefined, () => new Promise<void>(() => undefined));
    await vi.advanceTimersByTimeAsync(PUSH_FORGET_MS - 1);
    expect(end).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    await leaving;
    expect(end).toHaveBeenCalledOnce();
    expect(p.reload).toHaveBeenCalledOnce();
  });

  it("a session that expires keeps push", () => {
    const forget = vi.fn(() => Promise.resolve());
    setPushForget(forget);
    sessionLost(page());
    expect(forget).not.toHaveBeenCalled();
  });
});

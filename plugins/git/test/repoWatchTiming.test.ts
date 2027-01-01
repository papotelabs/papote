// RepoWatch's timing alone (views/repoWatch.ts), on fake timers with the view's helpers stood in:
// the changes of one git command read once, a change during a read followed once it ends, no read
// when the fingerprint did not move or a read began meanwhile, a refused watch said as false.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  onChange: null as (() => void) | null,
  refuse: false,
  fingerprint: "f1" as string | null,
  asked: 0,
  /** While set, a look at the fingerprint waits for it. */
  hold: null as Promise<void> | null,
}));

vi.mock("@papote/plugin/view", () => ({
  watchPaths: (_id: string, _paths: string[], onChange: () => void) => {
    if (host.refuse) return Promise.reject(new Error("too many watches"));
    host.onChange = onChange;
    return Promise.resolve({ stop: () => Promise.resolve() });
  },
  // The SDK's `ask` answers the checked value; these are the two keys RepoWatch reads of it.
  ask: async () => {
    host.asked += 1;
    if (host.hold !== null) await host.hold;
    const value = host.fingerprint === null ? { state: "not-repository", message: "x" } : { state: "ok", fingerprint: host.fingerprint };
    return { ok: true, value };
  },
  call: () => Promise.resolve(null),
  navigate: () => undefined,
}));

const { RepoWatch, SETTLE_MS } = await import("../views/repoWatch.ts");

interface View {
  reading: number;
  fingerprint?: string | null;
  load: ReturnType<typeof vi.fn<(asked?: boolean) => Promise<void>>>;
}

function view(more: Partial<View> = {}): View {
  return { reading: 0, load: vi.fn<(asked?: boolean) => Promise<void>>(() => Promise.resolve()), ...more };
}

/** Lets the promises queued by a settled change run. */
async function flush(): Promise<void> {
  for (let i = 0; i < 5; i += 1) await Promise.resolve();
}

beforeEach(() => {
  vi.useFakeTimers();
  Object.assign(host, { onChange: null, refuse: false, fingerprint: "f1", asked: 0, hold: null });
});

afterEach(() => {
  vi.useRealTimers();
});

describe("RepoWatch", () => {
  it("reads once for the changes of one command, after they settle", async () => {
    const v = view();
    expect(await new RepoWatch(() => v).watch()).toBe(true);
    host.onChange!();
    host.onChange!();
    vi.advanceTimersByTime(SETTLE_MS - 1);
    expect(v.load).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    await flush();
    expect(v.load).toHaveBeenCalledTimes(1);
    expect(v.load).toHaveBeenCalledWith(false);
  });

  it("follows a change that came while a read was out, once that read ends", async () => {
    const v = view({ reading: 1 });
    await new RepoWatch(() => v).watch();
    host.onChange!();
    vi.advanceTimersByTime(SETTLE_MS);
    await flush();
    expect(v.load).not.toHaveBeenCalled();
    v.reading = 0;
    vi.advanceTimersByTime(SETTLE_MS);
    await flush();
    expect(v.load).toHaveBeenCalledTimes(1);
  });

  it("reads only when the fingerprint moved, and not when a read began meanwhile", async () => {
    const v = view({ fingerprint: "f1" });
    await new RepoWatch(() => v).watch();
    host.onChange!();
    vi.advanceTimersByTime(SETTLE_MS);
    await flush();
    expect([host.asked, v.load.mock.calls.length]).toEqual([1, 0]);
    host.fingerprint = "f2";
    host.onChange!();
    vi.advanceTimersByTime(SETTLE_MS);
    await flush();
    expect(v.load).toHaveBeenCalledTimes(1);
    // Not a repository any more: no fingerprint to hold on to, so it reads.
    host.fingerprint = null;
    host.onChange!();
    vi.advanceTimersByTime(SETTLE_MS);
    await flush();
    expect(v.load).toHaveBeenCalledTimes(2);
    // The look at the fingerprint made the backend tell the view, which is reading already.
    host.fingerprint = "f3";
    const reading = view({ fingerprint: "f1" });
    const watch = new RepoWatch(() => reading);
    await watch.watch();
    host.onChange!();
    vi.advanceTimersByTime(SETTLE_MS);
    reading.reading = 1;
    await flush();
    expect(reading.load).not.toHaveBeenCalled();
  });

  it("has one look at the fingerprint out at a time, and looks once more after it for the changes meanwhile", async () => {
    const v = view({ fingerprint: "f1" });
    await new RepoWatch(() => v).watch();
    let release = (): void => undefined;
    host.hold = new Promise<void>((resolve) => { release = resolve; });
    host.onChange!();
    vi.advanceTimersByTime(SETTLE_MS);
    await flush();
    // A large repository: more changes settle while the look is out.
    for (let i = 0; i < 3; i += 1) {
      host.onChange!();
      vi.advanceTimersByTime(SETTLE_MS);
      await flush();
    }
    expect(host.asked).toBe(1);
    host.hold = null;
    host.fingerprint = "f2";
    release();
    await flush();
    expect(v.load).toHaveBeenCalledTimes(1);
    v.fingerprint = "f2";
    // That answer was asked before the later changes: looked at once more, the same, so not read again.
    vi.advanceTimersByTime(SETTLE_MS);
    await flush();
    expect(host.asked).toBe(2);
    expect(v.load).toHaveBeenCalledTimes(1);
  });

  it("says false when Papote refuses the watch, and does nothing with no view", async () => {
    host.refuse = true;
    expect(await new RepoWatch(() => null).watch()).toBe(false);
    host.refuse = false;
    await new RepoWatch(() => null).watch();
    host.onChange!();
    vi.advanceTimersByTime(SETTLE_MS);
    await flush();
    expect(host.asked).toBe(0);
  });
});

// The refresher (views/refresher.ts) against a stand-in shell and fake timers: the default
// interval, the one `settings.read` gives, and the `settings` notice that changes it.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { DEFAULT_REFRESH_MINUTES } from "../shared/types.ts";
import { FakeShell, type Handler } from "./fakeShell.ts";

const MINUTE = 60_000;

let shell: FakeShell;
const tick = vi.fn();
const minutes = vi.fn();

/** Lets the stand-in shell and the view talk: its messages go by timers, which are faked here. */
async function flush(): Promise<void> {
  for (let turn = 0; turn < 20; turn += 1) await vi.advanceTimersByTimeAsync(1);
}

async function start(settings: Handler): Promise<void> {
  shell = new FakeShell({ "settings.read": settings });
  shell.install();
  vi.resetModules();
  const { startRefresher } = await import("../views/refresher.ts");
  const { onInit } = await import("@papote/plugin/view");
  onInit(() => startRefresher(tick, minutes));
  shell.init("shell.tab", {});
  await flush();
}

beforeEach(() => {
  vi.useFakeTimers();
  tick.mockReset();
  minutes.mockReset();
});

afterEach(() => {
  vi.useRealTimers();
});

describe("the refresher", () => {
  it("reads again every default interval until the backend gives another", async () => {
    await start(() => ({}));
    expect(minutes).toHaveBeenLastCalledWith(DEFAULT_REFRESH_MINUTES);
    await vi.advanceTimersByTimeAsync(DEFAULT_REFRESH_MINUTES * MINUTE - 1000);
    expect(tick).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1000);
    expect(tick).toHaveBeenCalledTimes(1);
  });

  it("uses the interval `settings.read` gives, and keeps the default when it fails", async () => {
    await start(() => ({ refreshMinutes: 10 }));
    expect(minutes).toHaveBeenLastCalledWith(10);
    await start(() => { throw new Error("stopping"); });
    expect(minutes).toHaveBeenLastCalledWith(DEFAULT_REFRESH_MINUTES);
  });

  it("follows the `settings` notice, and ignores one that is not an interval", async () => {
    await start(() => ({ refreshMinutes: 10 }));
    shell.viewEvent("settings", { refreshMinutes: 2 });
    await flush();
    expect(minutes).toHaveBeenLastCalledWith(2);
    minutes.mockClear();
    for (const data of [{ refreshMinutes: 0 }, { refreshMinutes: 61 }, { refreshMinutes: "3" }, null]) shell.viewEvent("settings", data);
    await flush();
    expect(minutes).not.toHaveBeenCalled();
  });
});

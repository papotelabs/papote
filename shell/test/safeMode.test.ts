// @vitest-environment jsdom
// Safe mode's sources (state/safeMode.ts): the desktop app's flag, `?safe-mode` in the address, and
// Shift pressed while the boot screen shows (until the shell starts); and the boot seam the shell
// takes off `window` before any plugin code runs (api/launch.ts).

import { afterEach, describe, expect, it, vi } from "vitest";

afterEach(() => {
  vi.resetModules();
  delete window.__PAPOTE_SAFE_MODE__;
  window.history.replaceState(null, "", "/");
});

describe("safe mode", () => {
  it("is off by default", async () => {
    const { safeMode } = await import("../src/state/safeMode");
    expect(safeMode()).toBe(false);
  });

  it("is on with the app's flag, only when it is true", async () => {
    window.__PAPOTE_SAFE_MODE__ = true;
    expect((await import("../src/state/safeMode")).safeMode()).toBe(true);
    const { launchedInSafeMode } = await import("../src/state/safeMode");
    expect(launchedInSafeMode("true", "")).toBe(false);
    expect(launchedInSafeMode(1, "")).toBe(false);
  });

  it("is on with ?safe-mode in the address", async () => {
    window.history.replaceState(null, "", "/?safe-mode");
    expect((await import("../src/state/safeMode")).safeMode()).toBe(true);
    const { launchedInSafeMode } = await import("../src/state/safeMode");
    expect(launchedInSafeMode(undefined, "?a=1&safe-mode=1")).toBe(true);
    expect(launchedInSafeMode(undefined, "?unsafe-mode")).toBe(false);
  });

  it("is on with Shift pressed while the boot screen shows, and not after the shell started", async () => {
    const { safeMode, watchShiftAtBoot } = await import("../src/state/safeMode");
    const stop = watchShiftAtBoot(window);
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "a" }));
    expect(safeMode()).toBe(false);
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Shift", shiftKey: true }));
    expect(safeMode()).toBe(true);

    vi.resetModules();
    const fresh = await import("../src/state/safeMode");
    fresh.watchShiftAtBoot(window)();
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Shift", shiftKey: true }));
    expect(fresh.safeMode()).toBe(false);
    stop();
  });
});

describe("the launch seam", () => {
  it("is taken off window when launch.ts is evaluated, and still answers every reconnect", async () => {
    const launch = { url: "ws://127.0.0.1:4100", token: "ab".repeat(16) };
    const hook = vi.fn(() => Promise.resolve(launch));
    Object.defineProperty(window, "__PAPOTE_LAUNCH__", { value: hook, configurable: true, writable: false });
    const { getLaunch } = await import("../src/api/launch");
    expect("__PAPOTE_LAUNCH__" in window).toBe(false);
    await expect(getLaunch()).resolves.toEqual(launch);
    await expect(getLaunch()).resolves.toEqual(launch);
    expect(hook).toHaveBeenCalledTimes(2);
  });

  it("is taken by the boot guard too", async () => {
    Object.defineProperty(window, "__PAPOTE_LAUNCH__", { value: () => Promise.resolve(null), configurable: true });
    await import("../src/api/guard");
    expect("__PAPOTE_LAUNCH__" in window).toBe(false);
  });
});

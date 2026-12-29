// What the server is told of the person's settings for a pushed browser (state/pushPrefs.ts), and
// how a change is sent (state/push.ts): after a short wait, the last change winning, once across
// windows.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { DEFAULT_PREFS } from "../src/state/notificationPrefs";
import { PREFS_WAIT_MS } from "../src/state/push";
import { browserTimeZone, pushPrefsOf } from "../src/state/pushPrefs";
import { PREFS, rig } from "./pushRig";

describe("the preferences pushed", () => {
  it("are the kinds whose System switch is on, the text, the quietened workspaces and Do not disturb", () => {
    const prefs = structuredClone(DEFAULT_PREFS);
    prefs.kinds.notice.desktop = true;
    prefs.kinds["turn-finished"].desktop = false;
    prefs.showText = false;
    prefs.workspaces = { dev: "bell-only", ops: "needs-me", all: "everything" };
    prefs.dndUntil = 1_700_000_000_000;
    prefs.nightly = true;
    expect(pushPrefsOf(prefs, "Europe/Paris")).toEqual({
      kinds: ["needs-you", "notify", "notice"],
      showText: false,
      workspaces: { dev: "bell-only", ops: "needs-me" },
      dndUntil: 1_700_000_000_000,
      nightly: true,
      timeZone: "Europe/Paris",
    });
  });

  it("name the browser's time zone", () => {
    expect(browserTimeZone()).toMatch(/^[A-Za-z_]+(\/[A-Za-z_+-]+)*$/);
  });
});

describe("a change of the preferences", () => {
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { vi.useRealTimers(); });

  async function on() {
    const r = rig();
    await r.push.check();
    await r.push.turnOn();
    r.calls.length = 0;
    return r;
  }

  it("is sent once after the wait, the last one winning", async () => {
    const r = await on();
    r.state.prefs = { ...PREFS, showText: false };
    r.push.prefsChanged();
    r.state.prefs = { ...PREFS, nightly: true };
    r.push.prefsChanged();
    await vi.advanceTimersByTimeAsync(PREFS_WAIT_MS - 1);
    expect(r.calls).toEqual([]);
    await vi.advanceTimersByTimeAsync(1);
    expect(r.sent("push.updatePrefs")).toEqual([{ id: "ps_1", prefs: { ...PREFS, nightly: true } }]);
    expect(r.state.record.sent).toBe(JSON.stringify({ ...PREFS, nightly: true }));
  });

  it("is not sent again by a window that finds it sent", async () => {
    const r = await on();
    // Another window sent these already: its record says so.
    r.push.prefsChanged();
    await vi.advanceTimersByTimeAsync(PREFS_WAIT_MS);
    expect(r.calls).toEqual([]);
  });

  it("subscribes again when the id is no longer known, and sends nothing while off", async () => {
    const r = await on();
    r.answers["push.updatePrefs"] = () => Promise.resolve({ known: false });
    r.state.prefs = { ...PREFS, showText: false };
    r.push.prefsChanged();
    await vi.advanceTimersByTimeAsync(PREFS_WAIT_MS);
    expect(r.sent("push.subscribe")).toHaveLength(1);
    await r.push.turnOff();
    r.calls.length = 0;
    r.state.prefs = PREFS;
    r.push.prefsChanged();
    await vi.advanceTimersByTimeAsync(PREFS_WAIT_MS);
    expect(r.calls).toEqual([]);
  });
});

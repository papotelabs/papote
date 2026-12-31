// Settings › Notifications' preferences: the mockup's defaults, a stored value read field by
// field, and Do not disturb's times.

import { describe, expect, it } from "vitest";
import {
  DEFAULT_PREFS,
  dndActive,
  dndEnd,
  dndForAnHour,
  dndUntilClock,
  dndUntilTomorrow,
  parsePrefs,
} from "../src/state/notificationPrefs";

const local = (day: number, h: number, m = 0) => new Date(2026, 10, day, h, m).getTime();

describe("parsePrefs", () => {
  it("gives the mockup's defaults for nothing or garbage", () => {
    for (const raw of [undefined, null, 3, "x", []]) expect(parsePrefs(raw)).toEqual(DEFAULT_PREFS);
    expect(DEFAULT_PREFS.kinds["needs-you"]).toEqual({ toast: true, sound: true, soundName: "knock", desktop: true });
    expect(DEFAULT_PREFS.kinds.notify.soundName).toBe("chime");
    expect(DEFAULT_PREFS.kinds["turn-finished"].soundName).toBe("pop");
    expect(DEFAULT_PREFS.kinds["plugin-updated"]).toEqual({ toast: true, sound: false, soundName: "tick", desktop: false });
    expect(DEFAULT_PREFS.kinds.notice).toEqual({ toast: true, sound: false, soundName: "tick", desktop: false });
    expect(DEFAULT_PREFS).toMatchObject({ volume: 70, soundOnlyAway: true, dndUntil: null, nightly: false, needsYouThrough: false, showText: true, toastDuration: "all-10s", toastSeconds: 8 });
  });

  it("keeps each field that reads and defaults the others", () => {
    const p = parsePrefs({
      kinds: { notify: { toast: false, soundName: "marimba", desktop: "yes" }, notice: "loud" },
      volume: 140,
      dndUntil: 5,
      toastDuration: "forever",
      toastSeconds: 500,
      workspaces: { dev: "bell-only", mkt: "everything", x: "loud" },
      showText: false,
    });
    expect(p.kinds.notify).toEqual({ toast: false, sound: true, soundName: "marimba", desktop: true });
    expect(p.kinds.notice).toEqual(DEFAULT_PREFS.kinds.notice);
    expect(p.volume).toBe(100);
    expect(p.dndUntil).toBe(5);
    expect(p.toastDuration).toBe("all-10s");
    expect(p.toastSeconds).toBe(60);
    expect(parsePrefs({ toastSeconds: "ten" }).toastSeconds).toBe(8);
    expect(p.workspaces).toEqual({ dev: "bell-only" });
    expect(p.showText).toBe(false);
  });

  it("reads the toasts' corner, bottom left when missing or unreadable", () => {
    expect(DEFAULT_PREFS.toastPosition).toBe("bottom-left");
    expect(parsePrefs({ volume: 10 }).toastPosition).toBe("bottom-left");
    for (const bad of ["top", "Top-Right", 3, null]) expect(parsePrefs({ toastPosition: bad }).toastPosition).toBe("bottom-left");
    for (const corner of ["top-left", "top-right", "bottom-left", "bottom-right"]) expect(parsePrefs({ toastPosition: corner }).toastPosition).toBe(corner);
  });

  it("never shares the defaults' objects", () => {
    const p = parsePrefs(undefined);
    p.kinds.notify.toast = false;
    expect(DEFAULT_PREFS.kinds.notify.toast).toBe(true);
  });
});

describe("Do not disturb", () => {
  it("turns on for an hour, until 8:00 tomorrow, or until a time", () => {
    const now = local(20, 13, 20);
    expect(dndForAnHour(now)).toBe(local(20, 14, 20));
    expect(dndUntilTomorrow(now)).toBe(local(21, 8));
    expect(dndUntilClock("17:00", now)).toBe(local(20, 17));
    expect(dndUntilClock("9:30", now)).toBe(local(21, 9, 30));
    expect(dndUntilClock("13:20", now)).toBe(local(21, 13, 20));
    expect(dndUntilClock("25:00", now)).toBeNull();
    expect(dndUntilClock("noon", now)).toBeNull();
  });

  it("holds until its time, then by itself every night when asked", () => {
    const now = local(20, 13, 20);
    const until = local(20, 14, 20);
    expect(dndActive({ dndUntil: until, nightly: false }, now)).toBe(true);
    expect(dndActive({ dndUntil: until, nightly: false }, until)).toBe(false);
    expect(dndEnd({ dndUntil: null, nightly: true }, now)).toBeNull();
    expect(dndEnd({ dndUntil: null, nightly: true }, local(20, 23))).toBe(local(21, 8));
    expect(dndEnd({ dndUntil: null, nightly: true }, local(21, 7, 59))).toBe(local(21, 8));
    expect(dndEnd({ dndUntil: null, nightly: true }, local(21, 8))).toBeNull();
    // Both: the later end.
    expect(dndEnd({ dndUntil: local(21, 10), nightly: true }, local(20, 23))).toBe(local(21, 10));
  });
});

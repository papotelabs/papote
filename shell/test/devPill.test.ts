// The DEV pill's rules (state/devPill.ts): when this launch began, whether a rebuild is needed
// (the failed rebuild, a restart an agent asked for since the launch), the pill's mark and name,
// and its menu's items with why each is disabled.

import type { NotificationParams } from "@bindings/NotificationParams";
import { describe, expect, it } from "vitest";
import { restartBlock, type DevLoopState } from "../src/state/devLoop";
import { dl, restartBlockText } from "../src/state/devLoopStrings";
import { devMenu, launchTime, pillLabel, pillMark, rebuildNeed, restartRequested } from "../src/state/devPill";

const LAUNCH = 1_000;

const entry = (over: Partial<NotificationParams>): NotificationParams => ({ id: "n_1", kind: "notify", title: "Papote needs a restart", at: LAUNCH + 5, read: false, ...over });
const restart = (over: Partial<NotificationParams> = {}): NotificationParams => entry({ action: { label: "Rebuild and restart", app: "dev-restart" }, ...over });

const loop = (over: Partial<DevLoopState> = {}): DevLoopState => ({ active: true, buildFailedLog: null, phase: "idle", error: null, origin: null, ...over });

describe("when this launch began", () => {
  it("is the stored time, kept across a reload of the window", () => {
    const kept: string[] = [];
    expect(launchTime("900", 1_500, (at) => kept.push(at))).toBe(900);
    expect(kept).toEqual([]);
  });

  it("is now on the first load, and for a stored time that does not read as a past time", () => {
    const kept: string[] = [];
    const keep = (at: string) => { kept.push(at); };
    expect(launchTime(null, 1_500, keep)).toBe(1_500);
    expect(launchTime("", 1_501, keep)).toBe(1_501);
    expect(launchTime("soon", 1_502, keep)).toBe(1_502);
    expect(launchTime("-4", 1_503, keep)).toBe(1_503);
    // A clock moved back: the stored time is in the future.
    expect(launchTime("9000", 1_504, keep)).toBe(1_504);
    expect(kept).toEqual(["1500", "1501", "1502", "1503", "1504"]);
  });
});

describe("a restart asked for", () => {
  it("is a notify entry with the app action, raised since the launch", () => {
    expect(restartRequested([restart()], LAUNCH)).toBe(true);
    expect(restartRequested([restart({ at: LAUNCH })], LAUNCH)).toBe(true);
    // Read or not: only a restart answers it.
    expect(restartRequested([restart({ read: true })], LAUNCH)).toBe(true);
    // Raised before this launch: the restart that began it answered it.
    expect(restartRequested([restart({ at: LAUNCH - 1 })], LAUNCH)).toBe(false);
  });

  it("is no other entry: no button, a link, a command, another kind", () => {
    expect(restartRequested([], LAUNCH)).toBe(false);
    expect(restartRequested([entry({})], LAUNCH)).toBe(false);
    expect(restartRequested([entry({ action: { label: "Open", link: "/w/dev" } })], LAUNCH)).toBe(false);
    expect(restartRequested([entry({ action: { label: "Pull", command: "git.pull" } })], LAUNCH)).toBe(false);
    expect(restartRequested([restart({ kind: "needs-you" })], LAUNCH)).toBe(false);
  });
});

describe("whether a rebuild is needed", () => {
  it("is never so outside the dev loop", () => {
    expect(rebuildNeed(loop({ active: false }), [restart()], LAUNCH)).toEqual({ failed: false, requested: false });
  });

  it("tells the failed rebuild and the restart asked for, each on its own", () => {
    expect(rebuildNeed(loop(), [], LAUNCH)).toEqual({ failed: false, requested: false });
    expect(rebuildNeed(loop({ buildFailedLog: "b.log" }), [], LAUNCH)).toEqual({ failed: true, requested: false });
    expect(rebuildNeed(loop(), [restart()], LAUNCH)).toEqual({ failed: false, requested: true });
    expect(rebuildNeed(loop({ buildFailedLog: "b.log" }), [restart()], LAUNCH)).toEqual({ failed: true, requested: true });
  });

  it("marks and names the pill: the failed rebuild first", () => {
    expect(pillMark({ failed: false, requested: false })).toBeNull();
    expect(pillMark({ failed: false, requested: true })).toBe("requested");
    expect(pillMark({ failed: true, requested: true })).toBe("failed");
    expect(pillLabel({ failed: false, requested: false })).toBe(dl("pill.title"));
    expect(pillLabel({ failed: false, requested: true })).toBe(dl("pill.requested"));
    expect(pillLabel({ failed: true, requested: false })).toBe(dl("pill.failed"));
    // Each name starts with the visible "DEV" as a word of its own (WCAG 2.5.3, label in name).
    for (const need of [{ failed: false, requested: false }, { failed: false, requested: true }, { failed: true, requested: false }]) {
      expect(pillLabel(need)).toMatch(/^DEV\b/);
    }
  });
});

describe("what stops Rebuild and restart", () => {
  it("is being outside the dev loop, or Papote already restarting", () => {
    expect(restartBlock(loop({ active: false }))).toBe("inactive");
    expect(restartBlock(loop({ active: false, phase: "restarting" }))).toBe("inactive");
    expect(restartBlock(loop({ phase: "restarting" }))).toBe("restarting");
    expect(restartBlock(loop())).toBeNull();
    expect(restartBlock(loop({ phase: "checking" }))).toBeNull();
    expect(restartBlock(loop({ phase: "waiting" }))).toBeNull();
    expect(restartBlockText("inactive")).toBe(dl("act.inactive"));
    expect(restartBlockText("restarting")).toBe(dl("act.restarting"));
    expect(restartBlockText(null)).toBeNull();
  });
});

describe("the pill's menu", () => {
  const none = { failed: false, requested: false };

  it("disables Rebuild and restart with why outside the loop and while restarting", () => {
    expect(devMenu(loop({ active: false }), none).restart).toEqual({ disabled: true, detail: dl("act.inactive") });
    expect(devMenu(loop({ phase: "restarting" }), none).restart).toEqual({ disabled: true, detail: dl("act.restarting") });
    // Why it is disabled wins over why a rebuild is needed.
    expect(devMenu(loop({ phase: "restarting" }), { failed: true, requested: true }).restart.detail).toBe(dl("act.restarting"));
  });

  it("enables it in the loop, and says the wait, else why a rebuild is needed", () => {
    expect(devMenu(loop(), none).restart).toEqual({ disabled: false, detail: null });
    expect(devMenu(loop({ phase: "checking" }), none).restart).toEqual({ disabled: false, detail: null });
    expect(devMenu(loop({ phase: "waiting" }), { failed: false, requested: true }).restart).toEqual({ disabled: false, detail: dl("pill.waiting") });
    expect(devMenu(loop(), { failed: false, requested: true }).restart).toEqual({ disabled: false, detail: dl("pill.asked") });
    expect(devMenu(loop({ buildFailedLog: "b.log" }), { failed: true, requested: false }).restart).toEqual({ disabled: false, detail: dl("pill.previous") });
    expect(devMenu(loop({ buildFailedLog: "b.log" }), { failed: true, requested: true }).restart.detail).toBe(dl("pill.asked"));
  });

  it("enables the log only when this launch has a failed rebuild's log, and shows its path", () => {
    expect(devMenu(loop(), none).log).toEqual({ disabled: true, detail: dl("pill.noLog") });
    expect(devMenu(loop({ active: false }), none).log).toEqual({ disabled: true, detail: dl("pill.noLog") });
    expect(devMenu(loop({ buildFailedLog: "C:\\p\\target\\build-failed.log" }), { failed: true, requested: false }).log)
      .toEqual({ disabled: false, detail: "C:\\p\\target\\build-failed.log" });
  });
});

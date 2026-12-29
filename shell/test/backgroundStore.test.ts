// The background tray's store (state/background.ts) on the topic `background`: the snapshot and
// its patches, the empty slots, the workspace's own and the global ones, the wait before one
// shows, and the words read aloud for a change of count.

import type { BackgroundSnapshot } from "@bindings/BackgroundSnapshot";
import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";
import { Topics } from "../src/api/topics";
import {
  ANNOUNCE_AFTER_MS, SHOW_AFTER_MS, createAnnouncement, createTray, metaAround, percentOf, runningOf, showDelay, showsIn, sourceName, trayLabel, trayText,
} from "../src/state/background";
import { elapsedText } from "../src/state/turnStrings";
import { useTopicOf } from "../src/state/useTopic";
import { activity, fakeClock } from "./backgroundFakes";
import { FakeTransport, settle } from "./fakes";

const NOW = 10_000;

/** A tray on the topic, its snapshot answered with `slots`, in workspace `dev`. */
async function trayOn(slots: BackgroundSnapshot["slots"], run: (t: {
  ids: () => string[];
  labels: () => string[];
  set: (slot: number, value: unknown) => Promise<void>;
  clock: ReturnType<typeof fakeClock>;
  workspace: (slug: string | null) => void;
  error: () => string | null;
  transport: FakeTransport;
}) => Promise<void>): Promise<void> {
  // The store's module reads the client's topics only in `useBackgroundTray`, which no test here calls.
  const transport = new FakeTransport();
  const topics = new Topics(transport, (fn) => { fn(); });
  const clock = fakeClock(NOW);
  const [workspace, setWorkspace] = createSignal<string | null>("dev");
  let seq = 1;
  await createRoot(async (dispose) => {
    const tray = createTray(useTopicOf<BackgroundSnapshot>(topics, () => "background"), workspace, clock.deps);
    await settle();
    transport.of("sub")[0]?.resolve({ topic: "background", seq, snapshot: { slots } });
    await settle();
    await run({
      ids: () => tray.activities().map((a) => a.id),
      labels: () => tray.activities().map((a) => a.label),
      set: async (slot, value) => {
        seq += 1;
        transport.push({ topic: "background", seq, ops: [{ op: "set", path: ["slots", slot], value }] } as never);
        await settle();
      },
      clock,
      workspace: setWorkspace,
      error: tray.error,
      transport,
    });
    dispose();
  });
}

describe("the tray's activities", () => {
  it("are the snapshot's, the empty slots dropped, in the order they began", async () => {
    const slots = [activity("b", { startedAt: 5_000 }), null, activity("a", { startedAt: 2_000 }), activity("c", { startedAt: 5_000 })];
    await trayOn(slots, (t) => {
      expect(t.ids()).toEqual(["a", "b", "c"]);
      return Promise.resolve();
    });
    expect(runningOf(undefined)).toEqual([]);
  });

  it("are the workspace's own and those of no workspace", async () => {
    const slots = [activity("global"), activity("mine", { workspace: "dev", startedAt: 1 }), activity("other", { workspace: "diet", startedAt: 2 })];
    await trayOn(slots, async (t) => {
      expect(t.ids()).toEqual(["global", "mine"]);
      t.workspace("diet");
      await settle();
      expect(t.ids()).toEqual(["global", "other"]);
      t.workspace(null);
      await settle();
      expect(t.ids()).toEqual(["global"]);
    });
    expect(showsIn(activity("x", { workspace: "dev" }), null)).toBe(false);
  });

  it("follow the patches: one begins in a freed slot or at the end, changes, ends", async () => {
    await trayOn([activity("a"), null], async (t) => {
      await t.set(1, activity("b", { startedAt: 1_000 }));
      await t.set(2, activity("c", { startedAt: 2_000 }));
      expect(t.ids()).toEqual(["a", "b", "c"]);
      await t.set(1, activity("b", { startedAt: 1_000, label: "Compiling the Git plugin", progress: 0.5 }));
      expect(t.labels()).toEqual(["Work a", "Compiling the Git plugin", "Work c"]);
      await t.set(0, null);
      expect(t.ids()).toEqual(["b", "c"]);
      await t.set(2, null);
      await t.set(1, null);
      expect(t.ids()).toEqual([]);
      expect(t.transport.of("sub")).toHaveLength(1);
    });
  });

  it("says why the list could not be read", async () => {
    await trayOn([], (t) => {
      expect(t.error()).toBeNull();
      return Promise.resolve();
    });
    const [topic] = createSignal({ status: "error" as const, error: "This view keeps losing its updates.", data: undefined });
    createRoot((dispose) => {
      const tray = createTray(topic, () => "dev");
      expect(tray.error()).toBe("This view keeps losing its updates.");
      expect(tray.activities()).toEqual([]);
      dispose();
    });
  });
});

describe("the wait before an activity shows", () => {
  it("is what is left of 400 ms since it began, whatever the server's clock reads", () => {
    expect(showDelay(NOW, NOW)).toBe(SHOW_AFTER_MS);
    expect(showDelay(NOW - 150, NOW)).toBe(250);
    expect(showDelay(NOW - 400, NOW)).toBe(0);
    expect(showDelay(0, NOW)).toBe(0);
    // A server whose clock is ahead: never more than the whole wait.
    expect(showDelay(NOW + 60_000, NOW)).toBe(SHOW_AFTER_MS);
  });

  it("shows one that just began only once the wait is over", async () => {
    await trayOn([activity("old")], async (t) => {
      await t.set(1, activity("new", { startedAt: NOW }));
      expect(t.ids()).toEqual(["old"]);
      t.clock.advance(SHOW_AFTER_MS - 1);
      expect(t.ids()).toEqual(["old"]);
      t.clock.advance(1);
      expect(t.ids()).toEqual(["old", "new"]);
    });
  });

  it("never shows one that ended before its time, and keeps no timer for it", async () => {
    await trayOn([], async (t) => {
      await t.set(0, activity("brief", { startedAt: NOW }));
      expect(t.clock.waiting()).toBe(1);
      t.clock.advance(100);
      await t.set(0, null);
      expect(t.clock.waiting()).toBe(0);
      t.clock.advance(SHOW_AFTER_MS);
      expect(t.ids()).toEqual([]);
    });
  });

  it("does not start again when the activity changes while it waits or once it shows", async () => {
    await trayOn([], async (t) => {
      await t.set(0, activity("a", { startedAt: NOW }));
      t.clock.advance(300);
      await t.set(0, activity("a", { startedAt: NOW, progress: 0.2 }));
      expect(t.clock.waiting()).toBe(1);
      t.clock.advance(100);
      expect(t.ids()).toEqual(["a"]);
      await t.set(0, activity("a", { startedAt: NOW, progress: 0.9 }));
      expect(t.ids()).toEqual(["a"]);
      expect(t.clock.waiting()).toBe(0);
    });
  });

  it("drops its timers with the component", async () => {
    const clock = fakeClock(NOW);
    const [topic] = createSignal({ status: "ready" as const, error: null, data: { slots: [activity("a", { startedAt: NOW })] } });
    await createRoot(async (dispose) => {
      createTray(topic, () => null, clock.deps);
      await settle();
      expect(clock.waiting()).toBe(1);
      dispose();
    });
    expect(clock.waiting()).toBe(0);
  });
});

describe("the count read aloud", () => {
  it("is said once it has settled, and not when it comes back to what was said", async () => {
    const clock = fakeClock();
    const [count, setCount] = createSignal(0);
    await createRoot(async (dispose) => {
      const said = createAnnouncement(count, clock.deps);
      await settle();
      expect(said()).toBe("");
      setCount(1);
      await settle();
      setCount(2);
      await settle();
      clock.advance(ANNOUNCE_AFTER_MS - 1);
      expect(said()).toBe("");
      clock.advance(1);
      expect(said()).toBe("2 background tasks running");
      // One comes and goes within the second: nothing new is said.
      setCount(3);
      await settle();
      setCount(2);
      await settle();
      expect(clock.waiting()).toBe(0);
      setCount(1);
      await settle();
      clock.advance(ANNOUNCE_AFTER_MS);
      expect(said()).toBe("1 background task running");
      setCount(0);
      await settle();
      clock.advance(ANNOUNCE_AFTER_MS);
      expect(said()).toBe("Background tasks finished");
      setCount(4);
      await settle();
      dispose();
    });
    expect(clock.waiting()).toBe(0);
  });

  it("names the button by how many run, the name holding what shows beside the icon", () => {
    const one = [{ label: "Compiling the Git plugin" }];
    const two = [...one, { label: "Cloning a repository" }];
    expect(trayLabel([])).toBe("No background tasks");
    expect(trayText([])).toBeNull();
    expect(trayLabel(one)).toBe("Compiling the Git plugin: 1 background task running");
    expect(trayText(one)).toBe("Compiling the Git plugin");
    expect(trayLabel(two)).toBe("2 background tasks running");
    expect(trayText(two)).toBe("2 background tasks");
    for (const list of [one, two]) expect(trayLabel(list)).toContain(trayText(list) ?? "none");
  });
});

describe("a row's words", () => {
  it("name Papote, or the plugin by its name, its id when the workspace does not know it", () => {
    const names = (id: string) => (id === "git" ? "Git" : undefined);
    expect(sourceName({ kind: "papote", part: "plugin-host" }, names)).toBe("Papote");
    expect(sourceName({ kind: "plugin", plugin: "git" }, names)).toBe("Git");
    expect(sourceName({ kind: "plugin", plugin: "wiki" }, names)).toBe("wiki");
  });

  it("say how long it has run, what is left of its estimate, or that it runs late", () => {
    // The times are in the system's units ("12 sec"), as a turn's are.
    const [ran, left, last, none] = [elapsedText(12_000), elapsedText(40_000), elapsedText(1_000), elapsedText(0)];
    const running = { startedAt: NOW - 12_000 };
    expect(metaAround(running, NOW).join("Git")).toBe(`Git · ${ran}`);
    expect(metaAround({ ...running, expectedEndAt: NOW + 40_000 }, NOW).join("Git")).toBe(`Git · ${ran} · about ${left} left`);
    // The last second is a second, not none.
    expect(metaAround({ ...running, expectedEndAt: NOW + 200 }, NOW).join("Git")).toBe(`Git · ${ran} · about ${last} left`);
    expect(metaAround({ ...running, expectedEndAt: NOW }, NOW).join("Git")).toBe(`Git · ${ran} · taking longer than expected`);
    expect(metaAround({ ...running, expectedEndAt: NOW - 5_000 }, NOW).join("Git")).toBe(`Git · ${ran} · taking longer than expected`);
    // A server whose clock is ahead: never a negative time.
    expect(metaAround({ startedAt: NOW + 3_000 }, NOW).join("Papote")).toBe(`Papote · ${none}`);
  });

  it("give the bar whole percents within 0 and 100, none without a progress", () => {
    expect(percentOf({})).toBeNull();
    expect(percentOf({ progress: 0 })).toBe(0);
    expect(percentOf({ progress: 0.416 })).toBe(42);
    expect(percentOf({ progress: 7 })).toBe(100);
    expect(percentOf({ progress: Number.NaN })).toBeNull();
  });
});

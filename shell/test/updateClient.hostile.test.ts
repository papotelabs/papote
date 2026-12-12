// Hostile tests of the update store (state/updateClient.ts): a backend that answers garbage, a
// newer backend's states, answers that race the `update-status` events, a backend that rejects
// everything or never answers, and a person who clicks twice. The bridge is updateFakes.ts's
// manual one, so each test orders the answers and events itself.

import { describe, expect, it } from "vitest";
import { UpdatesController, type UpdateBridge } from "../src/state/updateClient";
import { AVAILABLE, READY, SETTINGS, available, downloading, manualBridge, ready, settle, startedWith, status, unstarted } from "./updateFakes";

describe("UpdatesController: answers it cannot draw", () => {
  // Fixed: update_status's answer was stored unchecked, so a newer backend's state reached
  // updateView, which returned undefined, and the card threw on `view.kind`.
  it("does not store an unknown state kind from a newer backend's first answer", async () => {
    const { c, fake } = unstarted();
    const done = c.start();
    await settle();
    fake.answer("update_status", { seq: 1, version: "0.4.0", channel: "stable", lastChecked: null, state: { kind: "installing", version: "0.5.0" } });
    fake.answer("update_settings_get", SETTINGS);
    await done;
    expect(c.state.status).toBeNull();
    expect(c.state.loadError).toBe("Papote's update status could not be read.");
  });

  it("does not store a first answer that is null, a string, an empty object or has a null version", async () => {
    for (const answer of [null, "idle", {}, { ...status({ kind: "idle" }), version: null }, { ...READY, state: { kind: "ready", version: null, notes: null } }]) {
      const { c, fake } = unstarted();
      const done = c.start();
      await settle();
      fake.answer("update_status", answer);
      fake.answer("update_settings_get", SETTINGS);
      await done;
      expect(c.state.status).toBeNull();
      expect(c.state.loadError).not.toBeNull();
    }
  });

  it("keeps the last good status when an event carries an unknown kind or misses fields", async () => {
    const { c, fake } = await startedWith(READY);
    // Each newer than the status held, so only the check of its shape drops it.
    fake.emit({ ...READY, seq: 2, state: { kind: "installing" } });
    fake.emit({ ...READY, seq: 3, state: { kind: "ready" } });
    fake.emit({ ...READY, seq: 4, channel: "nightly" });
    fake.emit({ ...READY, seq: 5, lastChecked: "yesterday" });
    fake.emit(undefined);
    expect(c.state.status).toEqual(READY);
  });

  it("drops a command answer of an unknown kind without throwing, the command no longer pending", async () => {
    const { c, fake } = await startedWith(AVAILABLE);
    const run = c.download();
    fake.answer("update_download", { ...AVAILABLE, seq: 2, state: { kind: "verifying", version: "0.3.0" } });
    await run;
    expect(c.state.status).toEqual(AVAILABLE);
    expect(c.state.command).toBeNull();
  });

  it("does not let a `__proto__` key in an event's JSON reach Object.prototype", async () => {
    const { c, fake } = await startedWith(status({ kind: "idle" }));
    const payload: unknown = JSON.parse('{"seq":2,"version":"1","channel":"stable","lastChecked":null,"state":{"kind":"idle"},"__proto__":{"polluted":true}}');
    fake.emit(payload);
    expect(({} as Record<string, unknown>).polluted).toBeUndefined();
    expect(c.state.status?.version).toBe("1");
  });
});

describe("UpdatesController: answers racing events", () => {
  // Fixed: the command's answer was applied after the events it raced, so a fast download's
  // `ready` event was overwritten by update_download's earlier `downloading 0`, for good.
  it("keeps a `ready` event that arrived before update_download's own `downloading` answer", async () => {
    const { c, fake } = await startedWith(AVAILABLE);
    const run = c.download();
    fake.emit(downloading(0, 2));
    fake.emit(ready(3));
    fake.answer("update_download", downloading(0, 2)); // the answer is the event of seq 2, again
    await run;
    expect(c.state.status).toEqual(ready(3));
  });

  it("does not move progress backwards when update_download's answer comes after a progress event", async () => {
    const { c, fake } = await startedWith(AVAILABLE);
    const run = c.download();
    fake.emit(downloading(60, 3));
    fake.answer("update_download", downloading(0, 2));
    await run;
    expect(c.state.status).toEqual(downloading(60, 3));
  });

  it("keeps an event that arrived before the first update_status answer", async () => {
    const { c, fake } = unstarted();
    const done = c.start();
    await settle();
    fake.emit(status({ kind: "checking" }, 2));
    fake.answer("update_status", status({ kind: "idle" }, 1));
    fake.answer("update_settings_get", SETTINGS);
    await done;
    expect(c.state.status?.state.kind).toBe("checking");
  });

  it("still applies a command's answer when no event came (a check skipped by the app)", async () => {
    const { c, fake } = await startedWith(status({ kind: "idle" }));
    const run = c.check();
    fake.answer("update_check", available(2));
    await run;
    expect(c.state.status).toEqual(available(2));
  });

  // Fixed with UpdateStatus.seq: the app sends its events from several threads, so they may
  // arrive out of order; the lower seq is the older and is dropped.
  it("keeps 'available' when a progress event sent before Cancel is delivered after it", async () => {
    const { c, fake } = await startedWith(downloading(10, 1));
    const run = c.cancel();
    fake.emit(available(3));
    fake.answer("update_cancel", available(3));
    await run;
    fake.emit(downloading(50, 2)); // stale: emitted before the abort, delivered after
    expect(c.state.status).toEqual(available(3));
  });

  it("keeps `ready` when a stale progress event is delivered after it", async () => {
    const { c, fake } = await startedWith(downloading(90, 1));
    fake.emit(ready(3));
    fake.emit(downloading(95, 2));
    expect(c.state.status).toEqual(ready(3));
  });

  it("keeps the wait when a stale `downloading` event arrives after `ready`, and ends it on a newer one", async () => {
    const { c, fake } = await startedWith(ready(5));
    c.installWhenClear();
    fake.emit(downloading(95, 4));
    expect(c.state.installWhenClear).toBe(true);
    fake.emit(status({ kind: "checking" }, 6)); // the wait is for this ready update only
    expect(c.state.installWhenClear).toBe(false);
  });
});

describe("UpdatesController: a backend that refuses everything", () => {
  const reasons: unknown[] = [
    "There is no Papote update to install.",
    new Error("Download Papote's update first."),
    { message: "an object, as a plugin error might be" },
    { code: 500 },
    42,
    null,
    undefined,
    "",
    "   \n\t ",
    `<img src=x onerror=alert(1)>${"x".repeat(10_000)}`,
  ];

  it("says each refusal in words, never `[object Object]`, `undefined` or a 10 kB sentence", async () => {
    const { c, fake } = await startedWith(AVAILABLE);
    for (const reason of reasons) {
      const run = c.download();
      fake.refuse("update_download", reason);
      await run;
      const text = c.state.actionError ?? "";
      expect(text).not.toBe("");
      expect(text).not.toMatch(/\[object |^undefined$|^null$/);
      expect(text.length).toBeLessThanOrEqual(300);
      expect(c.state.command).toBeNull();
      expect(c.state.status).toEqual(AVAILABLE);
    }
  });

  it("shows one refusal at a time: a second replaces the first rather than adding to it", async () => {
    const { c, fake } = await startedWith(READY);
    let run = c.install();
    fake.refuse("update_install", "Papote's update is already installing.");
    await run;
    run = c.install();
    fake.refuse("update_install", "There is no Papote update to install.");
    await run;
    expect(c.state.actionError).toBe("There is no Papote update to install.");
  });

  it("says why when listening to the app fails, and reads nothing", async () => {
    const bridge: UpdateBridge = {
      invoke: () => Promise.reject(new Error("must not be called")),
      listen: () => Promise.reject(new Error("event plugin missing")),
    };
    const c = new UpdatesController(() => Promise.resolve(bridge));
    await c.start();
    expect(c.state.loadError).toBe("event plugin missing");
    expect(c.state.status).toBeNull();
  });

  it("loads the bridge again on refresh after it failed, and reads the status then", async () => {
    let loads = 0;
    let listens = 0;
    const bridge: UpdateBridge = {
      invoke: <T,>(command: string) => Promise.resolve((command === "update_status" ? READY : SETTINGS) as T),
      listen: () => {
        listens += 1;
        return listens === 1 ? Promise.reject(new Error("event plugin missing")) : Promise.resolve(() => undefined);
      },
    };
    const c = new UpdatesController(() => {
      loads += 1;
      return loads === 1 ? Promise.reject(new Error("chunk failed")) : Promise.resolve(bridge);
    });
    await c.start();
    expect(c.state.loadError).toBe("chunk failed");
    await Promise.all([c.refresh(), c.refresh()]);
    expect(loads).toBe(2);
    expect(c.state.loadError).toBe("event plugin missing");
    await c.refresh();
    expect(listens).toBe(2);
    expect(c.state.loadError).toBeNull();
    expect(c.state.status?.state.kind).toBe("ready");
    expect(c.state.settings).toEqual(SETTINGS);
  });

  it("says why when the Tauri modules cannot be loaded", async () => {
    // eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors -- what a broken import may reject with
    const c = new UpdatesController(() => Promise.reject({ toString: () => "chunk failed" }));
    await c.start();
    expect(c.state.loadError).toBe("Papote could not do that.");
  });

  it("puts the settings back and says why when saving is refused, never leaving the radios disabled", async () => {
    const { c, fake } = await startedWith(status({ kind: "idle" }));
    const save = c.saveSettings({ ...SETTINGS, channel: "beta" });
    expect(c.state.savingSettings).toBe(true);
    expect(c.state.settings?.channel).toBe("beta");
    fake.refuse("update_settings_set", { weird: true });
    await save;
    expect(c.state.settings).toEqual(SETTINGS);
    expect(c.state.settingsError).toBe("Papote could not do that.");
    expect(c.state.savingSettings).toBe(false);
  });
});

describe("UpdatesController: a backend that never answers", () => {
  it("keeps one check in flight however often Check now is pressed, and sends nothing else meanwhile", async () => {
    const { c, fake } = await startedWith(status({ kind: "idle" }));
    void c.check();
    for (let i = 0; i < 20; i += 1) {
      void c.check();
      void c.download();
      void c.cancel();
      void c.install();
    }
    await settle();
    expect(fake.calls.map((x) => x.command)).toEqual(["update_check"]);
    expect(c.state.command).toBe("check");
  });

  it("never starts a check by itself, whatever the events say", async () => {
    const { fake } = await startedWith(status({ kind: "idle" }));
    for (let i = 0; i < 50; i += 1) fake.emit(status({ kind: i % 2 ? "checking" : "idle" }, i + 2));
    fake.emit(status({ kind: "error", message: "Checking for a Papote update failed: timed out" }, 60));
    await settle();
    expect(fake.calls).toHaveLength(0);
  });

  // Fixed: while update_check hung, `command` stayed "check" and every button of the card was
  // disabled, even once an event said the check was over (a timeout, or a new channel that
  // discards the check). An event that leaves `checking` now releases it.
  it("releases a check that never answers once an event says the app has left `checking`", async () => {
    const { c, fake } = await startedWith(status({ kind: "idle" }, 1));
    void c.check();
    fake.emit(status({ kind: "checking" }, 2));
    expect(c.state.command).toBe("check");
    fake.emit(status({ kind: "idle" }, 3)); // the channel changed: the app has moved on
    expect(c.state.command).toBeNull();
    void c.check();
    expect(fake.of("update_check")).toHaveLength(2);
  });

  it("releases it on the timeout's `error` too, and drops the hung check's late answer", async () => {
    const { c, fake } = await startedWith(status({ kind: "idle" }, 1));
    const run = c.check();
    fake.emit(status({ kind: "checking" }, 2));
    fake.emit(status({ kind: "error", message: "Checking for a Papote update timed out." }, 3));
    expect(c.state.command).toBeNull();
    fake.answer("update_check", status({ kind: "checking" }, 2));
    await run;
    expect(c.state.status?.state.kind).toBe("error");
    expect(c.state.command).toBeNull();
  });

  it("keeps the check pending until the app has said `checking`: an event before it does not release it", async () => {
    const { c, fake } = await startedWith(status({ kind: "idle" }, 1));
    void c.check();
    fake.emit(available(2)); // not the check's end: it has not started yet
    expect(c.state.command).toBe("check");
  });

  it("does not let the released check's late end or refusal touch the command sent after it", async () => {
    const { c, fake } = await startedWith(status({ kind: "idle" }, 1));
    const hung = c.check();
    fake.emit(status({ kind: "checking" }, 2));
    fake.emit(available(3));
    const next = c.download();
    expect(c.state.command).toBe("download");
    fake.refuse("update_check", "Checking for a Papote update failed: the feed is unreachable.");
    await hung;
    expect(c.state.command).toBe("download");
    expect(c.state.actionError).toBeNull();
    fake.answer("update_download", downloading(0, 4));
    await next;
    expect(c.state.command).toBeNull();
    expect(c.state.status).toEqual(downloading(0, 4));
  });

  it("does not hang start() on settings when the status answers (each read stands alone)", async () => {
    const { c, fake } = unstarted();
    void c.start();
    await settle();
    fake.answer("update_status", READY);
    await settle();
    expect(c.state.status).toEqual(READY);
    expect(c.state.settings).toBeNull();
  });
});

describe("UpdatesController: double clicks and the install wait", () => {
  it("sends one install for a double click on Install now", async () => {
    const { c, fake } = await startedWith(READY);
    void c.install();
    void c.install();
    await settle();
    expect(fake.of("update_install")).toHaveLength(1);
  });

  // Fixed: install() ended the wait before run() found another command under way and sent
  // nothing, so "Install when they finish" was silently forgotten.
  it("keeps 'Install when they finish' when the install cannot be sent because another command is under way", async () => {
    const { c, fake } = await startedWith(READY);
    c.installWhenClear();
    void c.cancel(); // any command in flight
    await c.install();
    expect(c.state.installWhenClear).toBe(true);
    expect(fake.of("update_install")).toHaveLength(0);
  });

  it("refuses to wait for an update that is not ready, whatever was clicked before", async () => {
    const { c } = await startedWith(AVAILABLE);
    c.installWhenClear();
    c.installWhenClear();
    expect(c.state.installWhenClear).toBe(false);
  });

  it("keeps Later for one version: a newer offer is news again", async () => {
    const { c, fake } = await startedWith(AVAILABLE);
    c.later("0.3.0");
    fake.emit(status({ kind: "available", version: "0.3.1", notes: null, date: null }, 2));
    expect(c.state.laterVersion).toBe("0.3.0");
    expect(c.state.status?.state).toMatchObject({ version: "0.3.1" });
  });
});

describe("UpdatesController: start and stop", () => {
  // Fixed: start() twice listened twice; stop() then released only the second listener.
  it("listens once however often start() is called, and stop() releases that listener", async () => {
    const { c, fake } = unstarted();
    const a = c.start();
    const b = c.start();
    await settle();
    expect(fake.listens()).toBe(1);
    expect(fake.of("update_status")).toHaveLength(1);
    fake.answer("update_status", READY);
    fake.answer("update_settings_get", SETTINGS);
    await Promise.all([a, b]);
    c.stop();
    expect(fake.listeners()).toBe(0);
  });

  it("releases the listener when stopped before listen() has answered", async () => {
    const fake = manualBridge();
    let unlistened = 0;
    let attach: ((off: () => void) => void) | null = null;
    const bridge: UpdateBridge = {
      invoke: (command, args) => fake.bridge.invoke(command, args),
      listen: () => new Promise((resolve) => { attach = resolve; }),
    };
    const c = new UpdatesController(() => Promise.resolve(bridge));
    const done = c.start();
    await settle();
    c.stop();
    (attach as ((off: () => void) => void) | null)?.(() => { unlistened += 1; });
    await settle();
    fake.calls.forEach((x) => { x.answer.resolve(x.command === "update_status" ? READY : SETTINGS); });
    await done;
    expect(unlistened).toBe(1);
  });

  it("never touches a bridge outside the desktop app, however it is driven", async () => {
    const c = new UpdatesController(null);
    await c.start();
    await c.check();
    await c.install();
    await c.saveSettings(SETTINGS);
    expect(c.state.desktop).toBe(false);
    expect(c.state.status).toBeNull();
    expect(c.state.actionError).toBe("Updates are handled by the desktop app.");
    expect(c.state.settings).toBeNull();
  });
});

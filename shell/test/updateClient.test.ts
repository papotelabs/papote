import type { UpdateSettings } from "@bindings/UpdateSettings";
import type { UpdateState } from "@bindings/UpdateState";
import type { UpdateStatus } from "@bindings/UpdateStatus";
import { afterEach, describe, expect, it, vi } from "vitest";

// The real bridge's modules, mocked: tauriBridge must load them and pass calls through.
const invoke = vi.hoisted(() => vi.fn<(cmd: string, args?: unknown) => Promise<unknown>>());
const listen = vi.hoisted(() => vi.fn<(event: string, cb: (e: { payload: unknown }) => void) => Promise<() => void>>());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen }));

import { UpdatesController, tauriBridge, updates, type UpdateBridge } from "../src/state/updateClient";
import { SETTINGS, settle, status } from "./updateFakes";

/** Each status newer than the one made before, as the app numbers them. */
let lastSeq = 0;
function nextStatus(state: UpdateState): UpdateStatus {
  lastSeq += 1;
  return status(state, lastSeq);
}

/** A refusal as Tauri gives it: the command's `Err(String)`, a plain string. */
class Refusal extends Error {
  constructor(readonly text: string) {
    super(text);
  }
}

/** A bridge whose commands answer from `answers` (a function may throw a Refusal). */
function fakeBridge(answers: Record<string, (args?: Record<string, unknown>) => unknown>) {
  const calls: { command: string; args?: Record<string, unknown> }[] = [];
  let emit: ((payload: unknown) => void) | null = null;
  let unlistened = 0;
  const bridge: UpdateBridge = {
    invoke: <T,>(command: string, args?: Record<string, unknown>) => {
      calls.push({ command, args });
      const answer = answers[command];
      if (!answer) return Promise.reject(new Error(`no ${command}`));
      try {
        return Promise.resolve(answer(args) as T);
      } catch (err: unknown) {
        // eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors -- Tauri rejects with the plain string
        return Promise.reject(err instanceof Refusal ? err.text : err);
      }
    },
    listen: (event, handler) => {
      expect(event).toBe("update-status");
      emit = handler;
      return Promise.resolve(() => { unlistened += 1; });
    },
  };
  return {
    bridge,
    calls,
    emit: (payload: unknown) => emit?.(payload),
    unlistened: () => unlistened,
  };
}

function started(answers: Record<string, (args?: Record<string, unknown>) => unknown>) {
  const fake = fakeBridge({
    update_status: () => nextStatus({ kind: "idle" }),
    update_settings_get: () => SETTINGS,
    ...answers,
  });
  const c = new UpdatesController(() => Promise.resolve(fake.bridge));
  return { c, fake };
}

afterEach(() => {
  invoke.mockReset();
  listen.mockReset();
});

describe("UpdatesController", () => {
  it("does nothing outside the desktop app", async () => {
    const c = new UpdatesController(null);
    await c.start();
    expect(c.state.desktop).toBe(false);
    expect(c.state.status).toBeNull();
    // The shell's own controller, in Node (no `isTauri`), is the browser one.
    expect(updates.state.desktop).toBe(false);
  });

  it("reads the status and settings, then follows the event, dropping malformed payloads", async () => {
    const { c, fake } = started({});
    await c.start();
    expect(c.state.status?.state.kind).toBe("idle");
    expect(c.state.settings).toEqual(SETTINGS);
    fake.emit(nextStatus({ kind: "downloading", version: "0.3.0", done: 10, total: 100 }));
    expect(c.state.status?.state).toEqual({ kind: "downloading", version: "0.3.0", done: 10, total: 100 });
    fake.emit({ state: "garbage" });
    expect(c.state.status?.state.kind).toBe("downloading");
    c.stop();
    expect(fake.unlistened()).toBe(1);
  });

  it("says why the status could not be read", async () => {
    const { c } = started({ update_status: () => { throw new Refusal("The updater is not running."); } });
    await c.start();
    expect(c.state.status).toBeNull();
    expect(c.state.loadError).toBe("The updater is not running.");
  });

  it("runs one command at a time and keeps its answer", async () => {
    const { c, fake } = started({ update_check: () => nextStatus({ kind: "available", version: "0.3.0", notes: null, date: null }) });
    await c.start();
    const first = c.check();
    expect(c.state.command).toBe("check");
    await c.download(); // ignored: a command is under way
    await first;
    expect(fake.calls.filter((x) => x.command === "update_download")).toHaveLength(0);
    expect(c.state.command).toBeNull();
    expect(c.state.status?.state.kind).toBe("available");
  });

  it("shows a refusal and clears it on the next command", async () => {
    let refuse = true;
    const { c } = started({
      update_download: () => {
        if (refuse) throw new Refusal("No update is available.");
        return nextStatus({ kind: "downloading", version: "0.3.0", done: 0, total: null });
      },
    });
    await c.start();
    await c.download();
    expect(c.state.actionError).toBe("No update is available.");
    refuse = false;
    await c.download();
    expect(c.state.actionError).toBeNull();
    expect(c.state.status?.state.kind).toBe("downloading");
  });

  it("waits to install, and the wait ends when the update is no longer ready", async () => {
    const { c, fake } = started({ update_status: () => nextStatus({ kind: "ready", version: "0.3.0", notes: null }) });
    await c.start();
    c.installWhenClear();
    expect(c.state.installWhenClear).toBe(true);
    c.cancelInstallWhenClear();
    expect(c.state.installWhenClear).toBe(false);
    c.installWhenClear();
    fake.emit(nextStatus({ kind: "error", message: "The installer is gone." }));
    expect(c.state.installWhenClear).toBe(false);
    // Not ready: there is nothing to wait for.
    c.installWhenClear();
    expect(c.state.installWhenClear).toBe(false);
  });

  it("installs, ending the wait; an install that could not start leaves the error status", async () => {
    const { c, fake } = started({
      update_status: () => nextStatus({ kind: "ready", version: "0.3.0", notes: null }),
      update_install: () => nextStatus({ kind: "error", message: "The installer could not start." }),
    });
    await c.start();
    c.installWhenClear();
    await c.install();
    expect(fake.calls.map((x) => x.command)).toContain("update_install");
    expect(c.state.installWhenClear).toBe(false);
    expect(c.state.status?.state).toEqual({ kind: "error", message: "The installer could not start." });
  });

  it("saves settings, and puts the old ones back when refused", async () => {
    let refuse = false;
    const { c, fake } = started({
      update_settings_set: (args) => {
        if (refuse) throw new Refusal("The settings file is read-only.");
        return (args as { settings: UpdateSettings }).settings;
      },
    });
    await c.start();
    await c.saveSettings({ ...SETTINGS, channel: "beta" });
    expect(c.state.settings?.channel).toBe("beta");
    expect(fake.calls.at(-1)).toEqual({ command: "update_settings_set", args: { settings: { ...SETTINGS, channel: "beta" } } });
    refuse = true;
    await c.saveSettings({ ...SETTINGS, check: "manual" });
    expect(c.state.settings).toEqual({ ...SETTINGS, channel: "beta" });
    expect(c.state.settingsError).toBe("The settings file is read-only.");
    expect(c.state.savingSettings).toBe(false);
  });

  it("marks Later for one version", async () => {
    const { c } = started({});
    await c.start();
    c.later("0.3.0");
    expect(c.state.laterVersion).toBe("0.3.0");
  });
});

describe("tauriBridge", () => {
  it("passes commands to invoke and event payloads to the handler", async () => {
    invoke.mockResolvedValue("ok");
    const unlisten = vi.fn();
    listen.mockImplementation((_event, cb) => {
      cb({ payload: { hello: 1 } });
      return Promise.resolve(unlisten);
    });
    const bridge = await tauriBridge();
    expect(await bridge.invoke("update_settings_set", { settings: SETTINGS })).toBe("ok");
    expect(invoke).toHaveBeenCalledWith("update_settings_set", { settings: SETTINGS });
    const seen: unknown[] = [];
    const off = await bridge.listen("update-status", (p) => { seen.push(p); });
    expect(seen).toEqual([{ hello: 1 }]);
    off();
    expect(unlisten).toHaveBeenCalled();
    await settle();
  });
});

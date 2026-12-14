import type { UpdateState } from "@bindings/UpdateState";
import { afterEach, describe, expect, it, vi } from "vitest";
import { SETTINGS, settle, status } from "./updateFakes";

// The Tauri modules, mocked to count what loaded them (a browser must never) and to play the app.
interface FakeApp {
  loaded: { core: number; event: number };
  status: unknown;
  emit: (payload: unknown) => void;
}
const app = vi.hoisted((): FakeApp => ({ loaded: { core: 0, event: 0 }, status: null, emit: () => {} }));
vi.mock("@tauri-apps/api/core", () => {
  app.loaded.core += 1;
  return {
    invoke: (command: string) => Promise.resolve(command === "update_status" ? app.status : SETTINGS),
  };
});
vi.mock("@tauri-apps/api/event", () => {
  app.loaded.event += 1;
  return {
    listen: (_event: string, cb: (e: { payload: unknown }) => void) => {
      app.emit = (payload) => { cb({ payload }); };
      return Promise.resolve(() => {});
    },
  };
});
// The router reads `window.location`, which Node has not: only the toast's View needs it.
const navigate = vi.hoisted(() => vi.fn<(to: string) => void>());
vi.mock("../src/state/router", () => ({
  navigate,
  framedWorkspace: () => "dev",
}));

const AVAILABLE: UpdateState = { kind: "available", version: "0.3.0", notes: null, date: null };
const READY: UpdateState = { kind: "ready", version: "0.3.0", notes: null };

/** The modules as the shell loads them, fresh for each test. */
async function shell() {
  // Updates on (Settings › Experimental): the toast is the feature tested here.
  (await import("../src/state/experimental")).takeFlags({ remoteMarketplace: false, updates: true });
  const { startUpdateToasts } = await import("../src/state/updateToast");
  const { updates } = await import("../src/state/updateClient");
  const { toasts } = await import("../src/state/toasts");
  return { startUpdateToasts, updates, toasts };
}

afterEach(() => {
  vi.resetModules();
  delete (globalThis as { isTauri?: unknown }).isTauri;
  app.loaded = { core: 0, event: 0 };
  navigate.mockClear();
});

describe("the update toast in a browser", () => {
  it("watches nothing, loads no Tauri module and raises no toast", async () => {
    // Node has no `isTauri`, as a browser has none: the shell's own controller is the browser one.
    expect((globalThis as { isTauri?: unknown }).isTauri).toBeUndefined();
    app.status = status(AVAILABLE, 1);
    const { startUpdateToasts, updates, toasts } = await shell();
    await updates.start();
    startUpdateToasts();
    await settle();
    expect(updates.state.desktop).toBe(false);
    expect(updates.state.status).toBeNull();
    expect(toasts.list).toHaveLength(0);
    expect(app.loaded).toEqual({ core: 0, event: 0 });
  });
});

describe("the update toast in the desktop app", () => {
  it("raises one toast whose Update now waits to install and opens Settings › Papote › Updates", async () => {
    (globalThis as { isTauri?: unknown }).isTauri = true;
    app.status = status(AVAILABLE, 1);
    const { startUpdateToasts, updates, toasts } = await shell();
    startUpdateToasts();
    startUpdateToasts(); // a second start is ignored: still one watcher
    await updates.start();
    await settle();
    app.emit(status(READY, 2));
    expect(toasts.list).toHaveLength(1);
    const [toast] = toasts.list;
    if (toast?.kind !== "view") throw new Error("expected the update toast");
    expect(toast.view).toMatchObject({ text: "Papote 0.3.0 is available", action: "Update now", from: "Papote" });
    toasts.act(toast.id);
    expect(navigate).toHaveBeenCalledWith("/settings/papote/updates?ws=dev");
    expect(toasts.list).toHaveLength(0);
    // Ready already: the install waits for the running turns, never cuts one.
    expect(updates.state.installWhenClear).toBe(true);
    expect(updates.state.status?.state.kind).toBe("ready");
    expect(updates.state.laterVersion).toBeNull();
    updates.stop();
  });

  it("with plugin updates too, Update now opens the one Update all confirmation, with no separate Papote run", async () => {
    (globalThis as { isTauri?: unknown }).isTauri = true;
    app.status = status(READY, 1);
    const { startUpdateToasts, updates, toasts } = await shell();
    const openUpdateAll = vi.fn();
    startUpdateToasts({
      digest: () => [{ name: "Git", version: "1.2.0", plugin: "git" }],
      security: () => [],
      securityText: () => "",
      withdrawn: () => [],
      withdrawnText: () => "",
      openUpdateAll,
    });
    await updates.start();
    await settle();
    const [toast] = toasts.list;
    if (toast?.kind !== "view") throw new Error("expected the update toast");
    expect(toast.view).toMatchObject({ text: "2 updates are available", action: "Update now" });
    toasts.act(toast.id);
    expect(openUpdateAll).toHaveBeenCalledOnce();
    expect(navigate).toHaveBeenCalledWith("/settings/plugins/marketplace?ws=dev");
    // Papote's install belongs to the confirmed run: the toast starts none.
    expect(updates.state.installWhenClear).toBe(false);
    updates.stop();
  });

  it("with only Papote's update and the plugins wired, Update now opens the same confirmation", async () => {
    (globalThis as { isTauri?: unknown }).isTauri = true;
    app.status = status(READY, 1);
    const { startUpdateToasts, updates, toasts } = await shell();
    const openUpdateAll = vi.fn();
    startUpdateToasts({ digest: () => [], security: () => [], securityText: () => "", withdrawn: () => [], withdrawnText: () => "", openUpdateAll });
    await updates.start();
    await settle();
    const [toast] = toasts.list;
    if (toast?.kind !== "view") throw new Error("expected the update toast");
    expect(toast.view).toMatchObject({ text: "Papote 0.3.0 is available", action: "Update now" });
    toasts.act(toast.id);
    expect(openUpdateAll).toHaveBeenCalledOnce();
    expect(updates.state.installWhenClear).toBe(false);
    updates.stop();
  });

  it("Update now on an available update downloads it, then waits to install once it is in", async () => {
    (globalThis as { isTauri?: unknown }).isTauri = true;
    app.status = status(AVAILABLE, 1);
    const { updates } = await shell();
    await updates.start();
    await settle();
    const pressed = updates.updateNow();
    expect(updates.state.installAfterDownload).toBe(true);
    app.emit(status({ kind: "downloading", version: "0.3.0", done: 0, total: null }, 2));
    app.emit(status(READY, 3));
    await pressed;
    expect(updates.state.installAfterDownload).toBe(false);
    expect(updates.state.installWhenClear).toBe(true);
    updates.stop();
  });
});

// Desktop notifications: the browser's Web Notification API, and in the desktop app the
// notification plugin's own commands (its page `Notification` reads "denied" on Windows).

import { describe, expect, it, vi } from "vitest";
import { createDesktopNotify, type DesktopDeps, type NotificationCtor } from "../src/state/desktopNotify";
import type { TauriBridge } from "../src/state/tauriBridge";

function appDeps(answers: Record<string, unknown>, fails: readonly string[] = []) {
  const calls: { command: string; args: Record<string, unknown> | undefined }[] = [];
  const bridge: TauriBridge = {
    invoke: <T,>(command: string, args?: Record<string, unknown>) => {
      calls.push({ command, args });
      if (fails.includes(command)) return Promise.reject(new Error(`no ${command}`));
      return Promise.resolve(answers[command] as T);
    },
    listen: () => Promise.resolve(() => undefined),
  };
  // The page's `Notification` the plugin injects on Windows: "denied" though the plugin allows.
  const injected = { permission: "denied" } as unknown as NotificationCtor;
  const deps: DesktopDeps = { inApp: () => true, bridge: () => Promise.resolve(bridge), web: () => injected, focus: () => undefined };
  return { deps, calls };
}

const note = { title: "Plan needs you", body: "Which colour?", tag: "n_1", onClick: () => undefined };

describe("desktop notifications in the app", () => {
  it("reads the permission from the plugin, not from the page's Notification", async () => {
    const { deps } = appDeps({ "plugin:notification|is_permission_granted": true });
    const d = createDesktopNotify(deps);
    expect(await d.check()).toBe("granted");
  });

  it("maps the plugin's answers: false is denied, null is not asked yet", async () => {
    expect(await createDesktopNotify(appDeps({ "plugin:notification|is_permission_granted": false }).deps).check()).toBe("denied");
    expect(await createDesktopNotify(appDeps({ "plugin:notification|is_permission_granted": null }).deps).check()).toBe("default");
  });

  it("says the app needs an update when the plugin does not answer", async () => {
    const { deps } = appDeps({}, ["plugin:notification|is_permission_granted"]);
    expect(await createDesktopNotify(deps).check()).toBe("app-missing");
  });

  it("asks through the plugin's request_permission", async () => {
    const { deps } = appDeps({ "plugin:notification|is_permission_granted": null, "plugin:notification|request_permission": "granted" });
    const d = createDesktopNotify(deps);
    await d.check();
    expect(await d.request()).toBe("granted");
    expect(d.permission()).toBe("granted");
  });

  it("shows through the plugin's notify, title and body only", async () => {
    const { deps, calls } = appDeps({ "plugin:notification|is_permission_granted": true });
    const d = createDesktopNotify(deps);
    await d.check();
    expect(d.show(note)).toBe(true);
    await vi.waitFor(() => { expect(calls.some((c) => c.command === "plugin:notification|notify")).toBe(true); });
    expect(calls.find((c) => c.command === "plugin:notification|notify")?.args).toEqual({ options: { title: "Plan needs you", body: "Which colour?" } });
    expect(d.show({ ...note, body: null })).toBe(true);
    await vi.waitFor(() => { expect(calls.filter((c) => c.command === "plugin:notification|notify")).toHaveLength(2); });
    expect(calls.filter((c) => c.command === "plugin:notification|notify")[1]?.args).toEqual({ options: { title: "Plan needs you" } });
  });

  it("shows nothing before the permission is granted", async () => {
    const { deps, calls } = appDeps({ "plugin:notification|is_permission_granted": false });
    const d = createDesktopNotify(deps);
    await d.check();
    expect(d.show(note)).toBe(false);
    expect(calls.some((c) => c.command === "plugin:notification|notify")).toBe(false);
  });
});

describe("desktop notifications in a browser", () => {
  function browserDeps(permission: NotificationPermission, answer: NotificationPermission = permission) {
    const made: { title: string; options: NotificationOptions | undefined }[] = [];
    class FakeNotification {
      static permission = permission;
      static requestPermission = () => Promise.resolve(answer);
      onclick: (() => void) | null = null;
      constructor(title: string, options?: NotificationOptions) { made.push({ title, options }); }
      close() { /* nothing to close */ }
    }
    const deps: DesktopDeps = {
      inApp: () => false,
      bridge: () => Promise.reject(new Error("no Tauri in a browser")),
      web: () => FakeNotification as unknown as NotificationCtor,
      focus: () => undefined,
    };
    return { deps, made };
  }

  it("reads and asks the Web Notification API", async () => {
    const { deps } = browserDeps("default", "granted");
    const d = createDesktopNotify(deps);
    expect(await d.check()).toBe("default");
    expect(await d.request()).toBe("granted");
  });

  it("shows with the entry's tag once granted", async () => {
    const { deps, made } = browserDeps("granted");
    const d = createDesktopNotify(deps);
    await d.check();
    expect(d.show(note)).toBe(true);
    expect(made).toEqual([{ title: "Plan needs you", options: { tag: "n_1", body: "Which colour?" } }]);
  });

  it("is unsupported without the API", async () => {
    const d = createDesktopNotify({ inApp: () => false, bridge: () => Promise.reject(new Error("none")), web: () => null, focus: () => undefined });
    expect(await d.check()).toBe("unsupported");
  });
});

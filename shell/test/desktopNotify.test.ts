// Desktop notifications: the browser's Web Notification API, and in the desktop app the
// notification plugin's own commands for the permission (its page `Notification` reads "denied" on
// Windows) and the app's `notify_clickable` for the notification, whose click comes back as an event.

import { describe, expect, it, vi } from "vitest";
import { CLICKS_KEPT, NOTIFICATION_CLICK_EVENT, createDesktopNotify, type DesktopDeps, type NotificationCtor } from "../src/state/desktopNotify";
import type { TauriBridge } from "../src/state/tauriBridge";

const NOTIFY = "plugin:notification|notify";
const CLICKABLE = "notify_clickable";
const ACK = "notification_click_ack";

/** `listenFails`: how many listens fail before one takes. */
function appDeps(answers: Record<string, unknown>, fails: readonly string[] = [], listenFails = 0) {
  const calls: { command: string; args: Record<string, unknown> | undefined }[] = [];
  const heard: { event: string; handler: (payload: unknown) => void }[] = [];
  /** Every step, in order: "clicked" when a click is told first, "ack" when it is acknowledged, then what each onClick adds. */
  const order: string[] = [];
  let failing = listenFails;
  const bridge: TauriBridge = {
    invoke: <T,>(command: string, args?: Record<string, unknown>) => {
      calls.push({ command, args });
      if (command === ACK) order.push("ack");
      if (fails.includes(command)) return Promise.reject(new Error(`no ${command}`));
      return Promise.resolve(answers[command] as T);
    },
    listen: (event, handler) => {
      if (failing > 0) {
        failing -= 1;
        return Promise.reject(new Error("no listen"));
      }
      heard.push({ event, handler });
      return Promise.resolve(() => undefined);
    },
  };
  // The page's `Notification` the plugin injects on Windows: "denied" though the plugin allows.
  const injected = { permission: "denied" } as unknown as NotificationCtor;
  const deps: DesktopDeps = {
    inApp: () => true,
    bridge: () => Promise.resolve(bridge),
    web: () => injected,
    focus: () => undefined,
    clicked: () => { order.push("clicked"); },
  };
  /** The app sends the window an event. */
  const emit = (event: string, payload: unknown) => { for (const l of heard) if (l.event === event) l.handler(payload); };
  const sent = (command: string) => calls.filter((c) => c.command === command);
  return { deps, calls, heard, emit, sent, order };
}

const GRANTED = { "plugin:notification|is_permission_granted": true };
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

  it("shows through the app's notify_clickable, with the entry's tag, and listens to the clicks once", async () => {
    const { deps, heard, sent } = appDeps(GRANTED);
    const d = createDesktopNotify(deps);
    await d.check();
    expect(d.show(note)).toBe(true);
    await vi.waitFor(() => { expect(sent(CLICKABLE)).toHaveLength(1); });
    expect(sent(CLICKABLE)[0]?.args).toEqual({ title: "Plan needs you", body: "Which colour?", tag: "n_1" });
    expect(d.show({ ...note, body: null, tag: "n_2" })).toBe(true);
    await vi.waitFor(() => { expect(sent(CLICKABLE)).toHaveLength(2); });
    expect(sent(CLICKABLE)[1]?.args).toEqual({ title: "Plan needs you", body: null, tag: "n_2" });
    expect(sent(NOTIFY)).toHaveLength(0);
    expect(heard.map((l) => l.event)).toEqual([NOTIFICATION_CLICK_EVENT]);
  });

  it("tells every click first, acknowledges it with its number, then calls the clicked notification's onClick, once; a tag it does not know opens nothing", async () => {
    const { deps, emit, sent, order } = appDeps(GRANTED);
    const d = createDesktopNotify(deps);
    await d.check();
    for (const tag of ["n_1", "n_2"]) d.show({ ...note, tag, onClick: () => { order.push(tag); } });
    await vi.waitFor(() => { expect(sent(CLICKABLE)).toHaveLength(2); });
    emit(NOTIFICATION_CLICK_EVENT, { tag: "n_2", click: 1 });
    expect(order.splice(0)).toEqual(["clicked", "ack", "n_2"]);
    expect(sent(ACK)[0]?.args).toEqual({ click: 1 });
    emit(NOTIFICATION_CLICK_EVENT, { tag: "n_2", click: 2 });
    emit(NOTIFICATION_CLICK_EVENT, { tag: "n_9", click: 3 });
    expect(order.splice(0)).toEqual(["clicked", "ack", "clicked", "ack"]);
    expect(sent(ACK).map((c) => c.args)).toEqual([{ click: 1 }, { click: 2 }, { click: 3 }]);
    emit(NOTIFICATION_CLICK_EVENT, "n_1");
    emit(NOTIFICATION_CLICK_EVENT, { tag: 1, click: 4 });
    // Without its number the click could not be acknowledged: not one the app sends.
    emit(NOTIFICATION_CLICK_EVENT, { tag: "n_1" });
    expect(order).toEqual([]);
    emit(NOTIFICATION_CLICK_EVENT, { tag: "n_1", click: 5 });
    expect(order).toEqual(["clicked", "ack", "n_1"]);
  });

  it("an app that refuses the ack (built before it, it focused already) still opens the entry", async () => {
    const { deps, emit, sent, order } = appDeps(GRANTED, [ACK]);
    const d = createDesktopNotify(deps);
    await d.check();
    d.show({ ...note, onClick: () => { order.push("open"); } });
    await vi.waitFor(() => { expect(sent(CLICKABLE)).toHaveLength(1); });
    emit(NOTIFICATION_CLICK_EVENT, { tag: "n_1", click: 1 });
    expect(order).toEqual(["clicked", "ack", "open"]);
  });

  it("never shows a clickable notification while the clicks are not heard; listens again at the next show", async () => {
    // The check's listen fails, then the first show's: that one is the plugin's, with no click.
    const { deps, emit, sent, heard } = appDeps(GRANTED, [], 2);
    const d = createDesktopNotify(deps);
    await d.check();
    const onClick = vi.fn();
    expect(d.show({ ...note, onClick })).toBe(true);
    await vi.waitFor(() => { expect(sent(NOTIFY)).toHaveLength(1); });
    expect(sent(CLICKABLE)).toHaveLength(0);
    expect(heard).toHaveLength(0);
    // The next show listens again, and it takes.
    expect(d.show({ ...note, tag: "n_2", onClick })).toBe(true);
    await vi.waitFor(() => { expect(sent(CLICKABLE)).toHaveLength(1); });
    expect(sent(NOTIFY)).toHaveLength(1);
    emit(NOTIFICATION_CLICK_EVENT, { tag: "n_1", click: 1 });
    expect(onClick).not.toHaveBeenCalled();
    emit(NOTIFICATION_CLICK_EVENT, { tag: "n_2", click: 2 });
    expect(onClick).toHaveBeenCalledTimes(1);
  });

  it("hears the clicks from the first check, before any notification (one shown before a reload)", async () => {
    const { deps, heard, emit, order } = appDeps(GRANTED);
    await createDesktopNotify(deps).check();
    expect(heard.map((l) => l.event)).toEqual([NOTIFICATION_CLICK_EVENT]);
    emit(NOTIFICATION_CLICK_EVENT, { tag: "n_old", click: 1 });
    expect(order).toEqual(["clicked", "ack"]);
  });

  it("keeps the clicks of the newest notifications only", async () => {
    const { deps, emit, sent } = appDeps(GRANTED);
    const d = createDesktopNotify(deps);
    await d.check();
    const clicked: string[] = [];
    for (let i = 0; i <= CLICKS_KEPT; i += 1) d.show({ ...note, tag: `n_${i}`, onClick: () => { clicked.push(`n_${i}`); } });
    await vi.waitFor(() => { expect(sent(CLICKABLE)).toHaveLength(CLICKS_KEPT + 1); });
    emit(NOTIFICATION_CLICK_EVENT, { tag: "n_0", click: 1 });
    emit(NOTIFICATION_CLICK_EVENT, { tag: "n_1", click: 2 });
    emit(NOTIFICATION_CLICK_EVENT, { tag: `n_${CLICKS_KEPT}`, click: 3 });
    expect(clicked).toEqual(["n_1", `n_${CLICKS_KEPT}`]);
  });

  it("falls back to the plugin's notify, title and body only, in an app without notify_clickable", async () => {
    const { deps, emit, sent } = appDeps(GRANTED, [CLICKABLE]);
    const d = createDesktopNotify(deps);
    await d.check();
    const onClick = vi.fn();
    expect(d.show({ ...note, onClick })).toBe(true);
    await vi.waitFor(() => { expect(sent(NOTIFY)).toHaveLength(1); });
    expect(sent(CLICKABLE)).toHaveLength(1);
    expect(sent(NOTIFY)[0]?.args).toEqual({ options: { title: "Plan needs you", body: "Which colour?" } });
    expect(d.show({ ...note, body: null })).toBe(true);
    await vi.waitFor(() => { expect(sent(NOTIFY)).toHaveLength(2); });
    expect(sent(NOTIFY)[1]?.args).toEqual({ options: { title: "Plan needs you" } });
    // The plugin's notification reports no click: nothing is kept for it.
    emit(NOTIFICATION_CLICK_EVENT, { tag: "n_1", click: 1 });
    expect(onClick).not.toHaveBeenCalled();
  });

  it("shows nothing before the permission is granted", async () => {
    const { deps, calls } = appDeps({ "plugin:notification|is_permission_granted": false });
    const d = createDesktopNotify(deps);
    await d.check();
    expect(d.show(note)).toBe(false);
    expect(calls.some((c) => c.command === NOTIFY || c.command === CLICKABLE)).toBe(false);
  });
});

describe("withdrawing in the app", () => {
  const REMOVE = "notification_remove";

  it("invokes notification_remove with the tags, nothing for an empty list", async () => {
    const { deps, sent } = appDeps(GRANTED);
    const d = createDesktopNotify(deps);
    d.withdraw([]);
    d.withdraw(["n_1", "n_2"]);
    await vi.waitFor(() => { expect(sent(REMOVE)).toHaveLength(1); });
    expect(sent(REMOVE)[0]?.args).toEqual({ tags: ["n_1", "n_2"] });
  });

  it("ignores an app that refuses the command, or a bridge that is not there", async () => {
    const refused = appDeps(GRANTED, [REMOVE]);
    createDesktopNotify(refused.deps).withdraw(["n_1"]);
    await vi.waitFor(() => { expect(refused.sent(REMOVE)).toHaveLength(1); });
    const none = createDesktopNotify({ ...appDeps(GRANTED).deps, bridge: () => Promise.reject(new Error("no bridge")) });
    expect(() => { none.withdraw(["n_1"]); }).not.toThrow();
    await Promise.resolve();
  });
});

describe("asking for attention", () => {
  const ATTENTION = "request_attention";

  it("invokes request_attention, with no arguments, in the app", async () => {
    const { deps, sent } = appDeps(GRANTED);
    createDesktopNotify(deps).requestAttention();
    await vi.waitFor(() => { expect(sent(ATTENTION)).toHaveLength(1); });
    expect(sent(ATTENTION)[0]?.args).toBeUndefined();
  });

  it("does nothing in a browser", async () => {
    const { deps, calls } = appDeps(GRANTED);
    const bridge = vi.fn(deps.bridge);
    createDesktopNotify({ ...deps, inApp: () => false, bridge }).requestAttention();
    await Promise.resolve();
    expect(bridge).not.toHaveBeenCalled();
    expect(calls).toEqual([]);
  });

  it("ignores an app that refuses the command, or a bridge that is not there", async () => {
    const refused = appDeps(GRANTED, [ATTENTION]);
    createDesktopNotify(refused.deps).requestAttention();
    await vi.waitFor(() => { expect(refused.sent(ATTENTION)).toHaveLength(1); });
    const bridge = vi.fn(() => Promise.reject(new Error("no bridge")));
    expect(() => { createDesktopNotify({ ...refused.deps, bridge }).requestAttention(); }).not.toThrow();
    await vi.waitFor(() => { expect(bridge).toHaveBeenCalledTimes(1); });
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
      clicked: () => undefined,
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

  it("a click is told first, then brings the window to the front, then calls the note's onClick", async () => {
    const shown: { onclick: (() => void) | null }[] = [];
    const order: string[] = [];
    class FakeNotification {
      static permission: NotificationPermission = "granted";
      static requestPermission = () => Promise.resolve(FakeNotification.permission);
      onclick: (() => void) | null = null;
      constructor() { shown.push(this); }
      close() { order.push("close"); }
    }
    const d = createDesktopNotify({
      inApp: () => false,
      bridge: () => Promise.reject(new Error("no Tauri in a browser")),
      web: () => FakeNotification as unknown as NotificationCtor,
      focus: () => { order.push("focus"); },
      clicked: () => { order.push("clicked"); },
    });
    await d.check();
    d.show({ ...note, onClick: () => { order.push("open"); } });
    shown[0]?.onclick?.();
    expect(order).toEqual(["clicked", "focus", "open", "close"]);
  });

  it("withdraw closes the notifications of those tags once, and the ones that were clicked or closed are not kept", async () => {
    const shown: { tag: string; closed: number; onclick: (() => void) | null; onclose: (() => void) | null }[] = [];
    class FakeNotification {
      static permission: NotificationPermission = "granted";
      static requestPermission = () => Promise.resolve(FakeNotification.permission);
      onclick: (() => void) | null = null;
      onclose: (() => void) | null = null;
      closed = 0;
      tag: string;
      constructor(_title: string, options?: NotificationOptions) { this.tag = options?.tag ?? ""; shown.push(this); }
      close() { this.closed += 1; }
    }
    const d = createDesktopNotify({
      inApp: () => false,
      bridge: () => Promise.reject(new Error("no Tauri in a browser")),
      web: () => FakeNotification as unknown as NotificationCtor,
      focus: () => undefined,
      clicked: () => undefined,
    });
    await d.check();
    for (const tag of ["n_1", "n_2", "n_3"]) d.show({ ...note, tag });
    shown[1]?.onclose?.();
    shown[2]?.onclick?.();
    d.withdraw([]);
    d.withdraw(["n_1", "n_2", "n_3", "n_unknown"]);
    d.withdraw(["n_1"]);
    expect(shown.map((s) => s.closed)).toEqual([1, 0, 1]);
  });

  it("withdraw keeps only the newest notifications", async () => {
    const shown: { closed: number }[] = [];
    class FakeNotification {
      static permission: NotificationPermission = "granted";
      static requestPermission = () => Promise.resolve(FakeNotification.permission);
      onclick: (() => void) | null = null;
      closed = 0;
      constructor() { shown.push(this); }
      close() { this.closed += 1; }
    }
    const d = createDesktopNotify({
      inApp: () => false,
      bridge: () => Promise.reject(new Error("none")),
      web: () => FakeNotification as unknown as NotificationCtor,
      focus: () => undefined,
      clicked: () => undefined,
    });
    await d.check();
    const tags = Array.from({ length: CLICKS_KEPT + 1 }, (_, i) => `n_${i}`);
    for (const tag of tags) d.show({ ...note, tag });
    d.withdraw(tags);
    expect(shown.filter((s) => s.closed === 0)).toHaveLength(1);
    expect(shown[0]?.closed).toBe(0);
  });

  it("is unsupported without the API", async () => {
    const d = createDesktopNotify({ inApp: () => false, bridge: () => Promise.reject(new Error("none")), web: () => null, focus: () => undefined, clicked: () => undefined });
    expect(await d.check()).toBe("unsupported");
  });
});

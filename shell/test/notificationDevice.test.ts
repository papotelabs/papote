// @vitest-environment jsdom
// Settings › Notifications › Notifications on this device, drawn over a real createPush (state/push.ts)
// with a fake browser and server (pushRig.ts): what each state shows, and the presses.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { rig as Rig } from "./pushRig";

const live = vi.hoisted(() => ({ applies: true, r: null as ReturnType<typeof Rig> | null }));
vi.mock("../src/state/pushLive", () => ({
  pushApplies: () => live.applies,
  get pushDevice() {
    if (live.r === null) throw new Error("no rig");
    return live.r.push;
  },
}));

import { ns } from "../src/state/notificationStrings";
import { whyWords } from "../src/state/pushWords";
import { devicePartShown, NotificationDevice } from "../src/ui/settings/NotificationDevice";
import { KEY, rig } from "./pushRig";

let dispose: (() => void) | undefined;
let r: ReturnType<typeof rig>;

beforeEach(() => {
  r = rig();
  live.r = r;
  live.applies = true;
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.replaceChildren();
});

const draw = () => {
  dispose = render(() => createComponent(NotificationDevice, {}), document.body);
};
const part = () => document.getElementById("notifications-device");
const button = (action: string) => document.querySelector<HTMLButtonElement>(`[data-action="${action}"]`);
const until = (check: () => boolean) => vi.waitFor(() => { expect(check()).toBe(true); });

describe("Notifications on this device", () => {
  it("is absent outside a browser tab of a remote Papote", () => {
    live.applies = false;
    draw();
    expect(devicePartShown()).toBe(false);
    expect(part()).toBeNull();
  });

  it("is absent when the server says it is not remote", async () => {
    r.answers["push.status"] = () => Promise.resolve({ available: false, reason: "not-remote" });
    await r.push.check();
    draw();
    expect(devicePartShown()).toBe(false);
    expect(part()).toBeNull();
  });

  it("says it is checking before the server answered, with the privacy line", () => {
    draw();
    expect(part()?.querySelector("[role=status]")?.textContent).toBe(ns("device.checking"));
    expect(part()?.getAttribute("aria-labelledby")).toBe("nt-device-h");
    expect(document.getElementById("nt-device-h")?.textContent).toBe(ns("device.title"));
    expect(part()?.textContent).toContain(ns("device.privacy"));
  });

  it("shows a failed status as an error with a retry that checks again", async () => {
    r.answers["push.status"] = () => Promise.reject(new Error("socket closed"));
    await r.push.check();
    draw();
    expect(part()?.querySelector("[role=alert]")?.textContent).toBe(ns("device.statusError", { error: "socket closed" }));
    r.answers["push.status"] = () => Promise.resolve({ available: true, publicKey: KEY });
    button("push-retry")?.click();
    await until(() => part()?.getAttribute("data-push") === "off");
    expect(button("push-on")?.textContent).toBe(ns("device.turnOn"));
  });

  it("says in words why this device cannot be alerted", async () => {
    r.facts.secure = false;
    await r.push.check();
    draw();
    const why = part()?.querySelector("[data-push-why]");
    expect(why?.getAttribute("data-push-why")).toBe("no-https");
    expect(why?.textContent).toBe(whyWords("no-https"));
    expect(button("push-on")).toBeNull();
  });

  it("turns on from the press, sends a test with its outcome, then turns off", async () => {
    await r.push.check();
    draw();
    expect(part()?.querySelector("[data-push-state]")?.textContent).toBe(ns("device.off"));
    button("push-on")?.click();
    await until(() => part()?.getAttribute("data-push") === "on");
    expect(part()?.querySelector("[data-push-state]")?.textContent).toBe(ns("device.on"));
    expect(button("push-on")).toBeNull();

    button("push-test")?.click();
    await until(() => part()?.querySelector("[data-push-note]") !== null);
    const note = part()?.querySelector("[data-push-note]");
    expect(note?.getAttribute("data-push-note")).toBe("test");
    expect(note?.getAttribute("role")).toBe("status");
    expect(note?.hasAttribute("data-bad")).toBe(false);

    button("push-off")?.click();
    await until(() => part()?.getAttribute("data-push") === "off");
    expect(r.sent("push.unsubscribe")).toHaveLength(1);
  });

  it("disables the buttons while one runs, and names what runs", async () => {
    await r.push.check();
    let answer: (v: unknown) => void = () => undefined;
    r.answers["push.subscribe"] = () => new Promise((resolve) => { answer = resolve; });
    draw();
    button("push-on")?.click();
    await until(() => r.sent("push.subscribe").length === 1);
    expect(r.push.busy()).toBe("on");
    expect(part()?.querySelector("[data-action]")?.textContent).toBe(ns("device.turningOn"));
    expect(part()?.querySelector<HTMLButtonElement>("[data-action]")?.disabled).toBe(true);
    answer({ id: "ps_9" });
    await until(() => part()?.getAttribute("data-push") === "on");
    expect(button("push-test")?.disabled).toBe(false);
  });

  it("tells a refusal as an alert", async () => {
    await r.push.check();
    r.answers["push.subscribe"] = () => Promise.reject(new Error("refused"));
    draw();
    button("push-on")?.click();
    await until(() => part()?.querySelector("[data-push-note]") !== null);
    const note = part()?.querySelector("[data-push-note]");
    expect(note?.getAttribute("role")).toBe("alert");
    expect(note?.hasAttribute("data-bad")).toBe(true);
    expect(part()?.getAttribute("data-push")).toBe("off");
  });
});

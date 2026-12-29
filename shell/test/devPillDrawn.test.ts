// @vitest-environment jsdom
// The DEV pill drawn (ui/frame/DevPill.tsx): nothing in a release build; in a dev build a button
// that opens the dev loop's menu, its items enabled by the dev loop's state, its dot and name
// while a rebuild is needed, and the menu's keys (arrows, Escape giving focus back, a press outside).

import type { NotificationParams } from "@bindings/NotificationParams";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import type { SetStoreFunction } from "solid-js/store";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { DevLoopState } from "../src/state/devLoop";

const LAUNCH = 1_000;
const IDLE: DevLoopState = { active: false, buildFailedLog: null, phase: "idle", error: null, origin: null };

/** The stores' setters, given by the mocks below once they are made. */
const stores = vi.hoisted((): { loop: unknown; bell: unknown } => ({ loop: null, bell: null }));
const fake = vi.hoisted(() => ({
  flavour: "dev",
  request: vi.fn(),
  openLog: vi.fn(() => Promise.resolve()),
  reload: vi.fn(),
}));
vi.mock("../src/state/flavour", () => ({ flavour: () => fake.flavour }));
vi.mock("../src/state/devLoopStart", async () => {
  const { createStore } = await import("solid-js/store");
  const [state, set] = createStore<DevLoopState>({ active: false, buildFailedLog: null, phase: "idle", error: null, origin: null });
  stores.loop = set;
  return { devLoop: { state, request: fake.request }, launchedAt: 1_000, openBuildLog: fake.openLog, reloadWindow: fake.reload };
});
vi.mock("../src/state/notifications", async () => {
  const { createStore } = await import("solid-js/store");
  const [state, set] = createStore<{ entries: NotificationParams[] }>({ entries: [] });
  stores.bell = set;
  return { bell: { state } };
});

const { DevPill } = await import("../src/ui/frame/DevPill");
const { dl } = await import("../src/state/devLoopStrings");

const setLoop = (state: Partial<DevLoopState>) => { (stores.loop as SetStoreFunction<DevLoopState>)(state); };
const setEntries = (entries: NotificationParams[]) => { (stores.bell as SetStoreFunction<{ entries: NotificationParams[] }>)("entries", entries); };
const asked = (at: number): NotificationParams => ({ id: `n_${String(at)}`, kind: "notify", title: "Papote needs a restart", at, read: true, action: { label: "Rebuild and restart", app: "dev-restart" } });

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  fake.flavour = "dev";
  setLoop(IDLE);
  setEntries([]);
  fake.request.mockClear();
  fake.openLog.mockClear();
  fake.reload.mockClear();
});

function mount(): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(DevPill, {}), host);
  return host;
}

const need = <T extends Element>(found: T | null, what: string): T => {
  if (!found) throw new Error(`no ${what}`);
  return found;
};
const pill = (host: HTMLElement) => need(host.querySelector<HTMLButtonElement>("[data-part=dev-pill]"), "pill");
const item = (action: string) => need(document.querySelector<HTMLButtonElement>(`[role=menu] [data-action=${action}]`), action);
const menu = () => document.querySelector("[role=menu]");
/** Opens the menu as a person does: the pill has the focus, then is pressed. */
const open = (host: HTMLElement) => {
  pill(host).focus();
  pill(host).click();
};
const key = (target: EventTarget, k: string) => { target.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true })); };

describe("the DEV pill", () => {
  it("is not drawn in a release build", () => {
    fake.flavour = "release";
    const host = mount();
    expect(host.querySelector("[data-part=dev-pill]")).toBeNull();
    expect(host.textContent).toBe("");
  });

  it("is a button that opens a menu, named for what it is, with no dot at rest", () => {
    const host = mount();
    const button = pill(host);
    expect(button.tagName).toBe("BUTTON");
    expect(button.textContent).toBe("DEV");
    expect(button.getAttribute("aria-label")).toBe(dl("pill.title"));
    expect(button.getAttribute("title")).toBe(dl("pill.title"));
    expect(button.getAttribute("aria-haspopup")).toBe("menu");
    expect(button.getAttribute("aria-expanded")).toBe("false");
    expect(button.dataset.rebuild).toBeUndefined();
    expect(host.querySelector("[data-part=dev-pill-dot]")).toBeNull();
    expect(menu()).toBeNull();
    button.click();
    expect(button.getAttribute("aria-expanded")).toBe("true");
    expect(menu()?.getAttribute("aria-label")).toBe(dl("pill.menu"));
    // A second press closes it.
    button.click();
    expect(menu()).toBeNull();
    expect(button.getAttribute("aria-expanded")).toBe("false");
  });

  it("outside the dev loop: Rebuild and restart and the log are disabled with why; Reload window works", () => {
    const host = mount();
    open(host);
    const restart = item("dev-restart");
    expect(restart.disabled).toBe(true);
    expect(restart.textContent).toContain(dl("act.restart"));
    expect(restart.textContent).toContain(dl("act.inactive"));
    const log = item("dev-open-log");
    expect(log.disabled).toBe(true);
    expect(log.textContent).toContain(dl("pill.noLog"));
    restart.click();
    log.click();
    expect(fake.request).not.toHaveBeenCalled();
    expect(fake.openLog).not.toHaveBeenCalled();
    const reload = item("dev-reload");
    expect(reload.disabled).toBe(false);
    reload.click();
    expect(fake.reload).toHaveBeenCalledTimes(1);
    expect(menu()).toBeNull();
  });

  it("in the dev loop: Rebuild and restart asks the dev loop's controller, and is disabled while restarting", () => {
    setLoop({ active: true });
    const host = mount();
    open(host);
    expect(item("dev-restart").disabled).toBe(false);
    expect(item("dev-open-log").disabled).toBe(true);
    item("dev-restart").click();
    expect(fake.request).toHaveBeenCalledTimes(1);
    expect(fake.request).toHaveBeenCalledWith();
    expect(menu()).toBeNull();
    setLoop({ phase: "restarting" });
    open(host);
    expect(item("dev-restart").disabled).toBe(true);
    expect(item("dev-restart").textContent).toContain(dl("act.restarting"));
  });

  it("marks the failed rebuild: a dot, the name saying why, and the log's item opening it", () => {
    setLoop({ active: true, buildFailedLog: "C:\\p\\build-failed.log" });
    const host = mount();
    const button = pill(host);
    expect(button.dataset.rebuild).toBe("failed");
    expect(button.getAttribute("aria-label")).toBe(dl("pill.failed"));
    expect(host.querySelector("[data-part=dev-pill-dot]")?.getAttribute("aria-hidden")).toBe("true");
    open(host);
    const log = item("dev-open-log");
    expect(log.disabled).toBe(false);
    expect(log.textContent).toContain("C:\\p\\build-failed.log");
    expect(item("dev-restart").textContent).toContain(dl("pill.previous"));
    log.click();
    expect(fake.openLog).toHaveBeenCalledTimes(1);
  });

  it("marks a restart an agent asked for since the launch, read or not, and no older one", () => {
    setLoop({ active: true });
    setEntries([asked(LAUNCH - 10)]);
    const host = mount();
    const button = pill(host);
    expect(button.dataset.rebuild).toBeUndefined();
    setEntries([asked(LAUNCH + 10), asked(LAUNCH - 10)]);
    expect(button.dataset.rebuild).toBe("requested");
    expect(button.getAttribute("aria-label")).toBe(dl("pill.requested"));
    expect(host.querySelector("[data-part=dev-pill-dot]")).not.toBeNull();
    open(host);
    expect(item("dev-restart").textContent).toContain(dl("pill.asked"));
    // Outside the dev loop no restart can answer it: no mark.
    setLoop({ active: false });
    expect(button.dataset.rebuild).toBeUndefined();
    expect(host.querySelector("[data-part=dev-pill-dot]")).toBeNull();
  });
});

describe("the DEV pill's menu from the keyboard", () => {
  it("takes focus on its first enabled item, moves with the arrows, and Escape gives focus back to the pill", async () => {
    setLoop({ active: true });
    const host = mount();
    open(host);
    await vi.waitFor(() => { expect(document.activeElement).toBe(item("dev-restart")); });
    key(item("dev-restart"), "ArrowDown");
    expect(document.activeElement).toBe(item("dev-reload"));
    // The log's item is disabled: the arrows pass it.
    key(item("dev-reload"), "ArrowDown");
    expect(document.activeElement).toBe(item("dev-restart"));
    key(item("dev-restart"), "ArrowUp");
    expect(document.activeElement).toBe(item("dev-reload"));
    key(item("dev-reload"), "Escape");
    expect(menu()).toBeNull();
    expect(document.activeElement).toBe(pill(host));
    expect(fake.reload).not.toHaveBeenCalled();
  });

  it("closes on a press outside, not on a press in it", () => {
    const host = mount();
    open(host);
    need(menu(), "menu").dispatchEvent(new MouseEvent("pointerdown", { bubbles: true }));
    expect(menu()).not.toBeNull();
    document.body.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true }));
    expect(menu()).toBeNull();
    expect(pill(host).getAttribute("aria-expanded")).toBe("false");
  });
});

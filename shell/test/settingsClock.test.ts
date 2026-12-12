// @vitest-environment jsdom
// Settings lines that tell a time, drawn: the Papote card announces its update state, never the
// "checked 4 min ago" that moves on each tick; Marketplace › Advanced's "checked … ago" follows
// the page's clock rather than standing still between store changes.

import type { UpdateStatus } from "@bindings/UpdateStatus";
import { createComponent, createSignal } from "solid-js";
import { createStore } from "solid-js/store";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { PapoteCard } from "../src/ui/settings/PapoteCard";
import { PluginUpdatesSection } from "../src/ui/settings/PluginUpdatesSection";

/** The clock at the start of each test, and the last checks, a minute before it. */
const T0 = vi.hoisted(() => 1_000_000_000_000);

vi.mock("../src/state/updateClient", async () => {
  const { createStore: store } = await import("solid-js/store");
  const status: UpdateStatus = { seq: 1, version: "0.4.0", channel: "stable", lastChecked: T0 - 60_000, state: { kind: "idle" } };
  const [state] = store({
    desktop: true, status, loadError: null, settings: null, settingsError: null, savingSettings: false, command: null,
    actionError: null, installWhenClear: false, installAfterDownload: false, laterVersion: null,
  });
  return { NOT_DESKTOP_TEXT: "Updates are handled by the desktop app.", updates: { state, check: vi.fn() } };
});
vi.mock("../src/state/pluginUpdates", () => {
  const [pluginUpdates] = createStore({ load: { status: "ready" }, offers: [], withdrawn: [], checkedAt: T0 - 60_000, review: {}, settled: true });
  return { pluginUpdates };
});

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  vi.useRealTimers();
});

function mount(draw: () => Element): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => draw(), host);
  return host;
}

describe("the Papote card's live region", () => {
  it("says the state, and not the time of the last check, as the clock ticks", () => {
    vi.useFakeTimers({ now: T0 });
    const host = mount(() => createComponent(PapoteCard, {}) as Element);
    const spoken = () => [...host.querySelectorAll("[aria-live]")].map((el) => el.textContent);
    expect(spoken()).toEqual(["Papote is up to date"]);
    vi.advanceTimersByTime(5 * 60_000);
    expect(spoken()).toEqual(["Papote is up to date"]);
    // The line people read still moves on.
    expect(host.textContent).toContain("checked");
  });
});

describe("Marketplace › Advanced's last check", () => {
  it("follows the page's clock", () => {
    const [now, setNow] = createSignal(T0);
    const host = mount(() => createComponent(PluginUpdatesSection, { get now() { return now(); } }) as Element);
    const line = () => host.querySelector('[data-part="checked-line"]')?.textContent ?? "";
    const before = line();
    setNow(T0 + 3 * 3_600_000);
    expect(line()).not.toBe(before);
  });
});

// @vitest-environment jsdom
// Settings › Notifications › Advanced, drawn: its on/off choices are switches named by their row,
// the nightly hours written by the locale's time format; a press asks for the other value.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { formatHour } from "../src/state/format";
import { NIGHT_FROM, NIGHT_TO, notificationPrefs, type NotificationPrefs } from "../src/state/notificationPrefs";
import { ns } from "../src/state/notificationStrings";
import { NotificationAdvanced } from "../src/ui/settings/NotificationAdvanced";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

describe("formatHour", () => {
  it("writes a whole hour as the locale writes a time", () => {
    expect(formatHour(22, "en-GB")).toBe("22:00");
    expect(formatHour(8, "en-US")).toMatch(/^8:00\s?AM$/u);
  });
});

describe("Notifications › Advanced", () => {
  it("draws its choices as switches and asks for the other value on a press", () => {
    const change = vi.fn<(fn: (p: NotificationPrefs) => void) => void>();
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(NotificationAdvanced, { change }), host);

    expect(host.querySelector('input[type="checkbox"]')).toBeNull();
    const switches = [...host.querySelectorAll('[role="switch"]')].map((s) => s.getAttribute("data-setting"));
    expect(switches).toEqual(["nightly", "needsYouThrough", "showText"]);

    const nightly = host.querySelector<HTMLButtonElement>('[data-setting="nightly"]');
    expect(nightly?.getAttribute("aria-label")).toBe(`Every night, from ${formatHour(NIGHT_FROM)} to ${formatHour(NIGHT_TO)}`);
    // A row with a detail says it to the switch too.
    const through = host.querySelector('[data-setting="needsYouThrough"]');
    const hint = through?.getAttribute("aria-describedby");
    expect(hint).toBeTruthy();
    const detail = host.querySelector(`[id="${hint ?? ""}"]`);
    expect(detail).not.toBeNull();
    expect(detail?.textContent).toBe(ns("adv.throughDetail"));
    // No stray separator before the summary's hint.
    expect(host.querySelector("summary")?.textContent).not.toContain("·");

    nightly?.click();
    expect(change).toHaveBeenCalledTimes(1);
    const prefs = { ...notificationPrefs };
    change.mock.calls[0]?.[0](prefs);
    expect(prefs.nightly).toBe(!notificationPrefs.nightly);
  });

  it("offers the four corners, first, bottom left marked as the default, and asks for the one pressed", () => {
    const change = vi.fn<(fn: (p: NotificationPrefs) => void) => void>();
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(NotificationAdvanced, { change }), host);

    const group = host.querySelector<HTMLElement>('[role="radiogroup"][data-setting="toastPosition"]');
    expect(host.querySelector("h3")?.textContent).toBe("Toast position");
    expect(group?.getAttribute("aria-label")).toBe("Toast position");
    // The hint says a phone keeps them at the bottom and the system places its own.
    expect(host.querySelector(`[id="${group?.getAttribute("aria-describedby") ?? ""}"]`)?.textContent).toBe(ns("adv.positionNote"));
    const radios = [...(group?.querySelectorAll<HTMLInputElement>('input[type="radio"]') ?? [])];
    expect(radios.map((r) => r.closest("label")?.textContent)).toEqual(["Top left", "Top right", "Bottom left default", "Bottom right"]);
    expect(radios.find((r) => r.checked)?.value).toBe("bottom-left");

    radios[1]?.click();
    expect(change).toHaveBeenCalledTimes(1);
    const prefs = { ...notificationPrefs };
    change.mock.calls[0]?.[0](prefs);
    expect(prefs.toastPosition).toBe("top-right");
  });
});

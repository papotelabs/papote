// @vitest-environment jsdom
// Settings › Notifications › What reaches you, its "?": a popover saying what the Toast, Sound and
// System columns mean, opened and closed by its button, closed by Escape or a press outside, focus
// back on the button.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { ns } from "../src/state/notificationStrings";
import { NotificationColumnsHelp } from "../src/ui/settings/NotificationColumnsHelp";

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function draw() {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(NotificationColumnsHelp, {}), host);
  const button = host.querySelector<HTMLButtonElement>('[data-action="columns-help"]');
  if (!button) throw new Error("no ? button");
  const panel = () => document.querySelector<HTMLElement>("[data-columns-help]");
  return { host, button, panel };
}

async function openIt(button: HTMLButtonElement, panel: () => HTMLElement | null): Promise<HTMLElement> {
  button.focus();
  button.click();
  const p = panel();
  if (!p) throw new Error("not open");
  // Focus goes into the panel once it is drawn.
  await vi.waitFor(() => { expect(p.contains(document.activeElement)).toBe(true); });
  return p;
}

describe("What the columns mean", () => {
  it("is a named button, closed at first", () => {
    const { button, panel } = draw();
    expect(button.getAttribute("aria-label")).toBe("What the columns mean");
    expect(button.getAttribute("aria-expanded")).toBe("false");
    expect(button.getAttribute("aria-haspopup")).toBe("dialog");
    expect(button.hasAttribute("aria-controls")).toBe(false);
    expect(panel()).toBeNull();
  });

  it("opens a labelled popover that says each column, and closes on a second press", async () => {
    const { button, panel } = draw();
    const p = await openIt(button, panel);
    expect(button.getAttribute("aria-expanded")).toBe("true");
    expect(button.getAttribute("aria-controls")).toBe(p.id);
    expect(p.getAttribute("role")).toBe("dialog");
    expect(p.getAttribute("aria-label")).toBe(ns("kinds.help"));
    const rows = [...p.querySelectorAll("dl > div")].map((d) => [d.querySelector("dt")?.textContent, d.querySelector("dd")?.textContent]);
    expect(rows).toEqual([
      [ns("kinds.toast"), ns("kinds.help.toast")],
      [ns("kinds.sound"), ns("kinds.help.sound")],
      [ns("kinds.desktop"), ns("kinds.help.desktop")],
    ]);
    expect(ns("kinds.help.desktop")).toContain("only while Papote is not in front");

    button.click();
    expect(panel()).toBeNull();
    expect(button.getAttribute("aria-expanded")).toBe("false");
    expect(button.hasAttribute("aria-controls")).toBe(false);
  });

  it("closes on Escape, focus back on the button", async () => {
    const { button, panel } = draw();
    await openIt(button, panel);
    document.activeElement?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    expect(panel()).toBeNull();
    expect(document.activeElement).toBe(button);
  });

  it("closes on a press outside it", async () => {
    const { button, panel } = draw();
    await openIt(button, panel);
    document.body.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    expect(panel()).toBeNull();
    expect(button.getAttribute("aria-expanded")).toBe("false");
  });
});

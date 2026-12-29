// @vitest-environment jsdom
// The background tray drawn in a page (ui/frame/BackgroundTray.tsx): greyed while nothing runs, its
// name and what shows beside the icon while something does, the popover's rows, its keys, and the
// count read aloud.

import type { BackgroundActivity } from "@bindings/BackgroundActivity";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { ANNOUNCE_AFTER_MS } from "../src/state/background";
import { elapsedText } from "../src/state/turnStrings";
import { BackgroundTray, TRAY_POP_ID } from "../src/ui/frame/BackgroundTray";
import { activity, fakeClock } from "./backgroundFakes";

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

const NAMES: Record<string, string> = { git: "Git" };

function mount(initial: BackgroundActivity[], options: { problem?: string | null; clock?: ReturnType<typeof fakeClock> } = {}) {
  const [activities, setActivities] = createSignal(initial);
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(
    () =>
      createComponent(BackgroundTray, {
        get activities() { return activities(); },
        pluginName: (id: string) => NAMES[id],
        problem: options.problem ?? null,
        ...(options.clock ? { deps: options.clock.deps } : {}),
      }),
    host,
  );
  const button = host.querySelector<HTMLButtonElement>('[data-status="background"]');
  if (!button) throw new Error("the tray drew no button");
  return { host, button, setActivities, pop: () => document.getElementById(TRAY_POP_ID) };
}

/** Lets the overlay's frame (focus) and the effects run. */
async function drawn(): Promise<void> {
  await new Promise((resolve) => { requestAnimationFrame(() => { resolve(null); }); });
  await Promise.resolve();
}

describe("the tray's button", () => {
  it("is greyed and still while nothing runs, and says so", () => {
    const t = mount([]);
    expect(t.button.getAttribute("aria-label")).toBe("No background tasks");
    expect(t.button.hasAttribute("data-running")).toBe(false);
    expect(t.button.dataset.from).toBe("Papote: no background tasks");
    expect(t.host.querySelector("[data-part=background-text]")).toBeNull();
    // No spinner while nothing runs; it comes with the first activity.
    expect(t.button.querySelector('[data-icon="circle-check"]')).not.toBeNull();
    expect(t.button.querySelector('[data-icon="loader"]')).toBeNull();
    t.setActivities([activity("a")]);
    expect(t.button.querySelector('[data-icon="loader"]')).not.toBeNull();
    t.setActivities([]);
    expect(t.button.getAttribute("aria-haspopup")).toBe("dialog");
    expect(t.button.getAttribute("aria-expanded")).toBe("false");
  });

  it("names how many run, and shows the one activity's label or the count beside the icon", () => {
    const t = mount([activity("a", { label: "Compiling the Git plugin" })]);
    expect(t.button.getAttribute("aria-label")).toBe("Compiling the Git plugin: 1 background task running");
    expect(t.button.dataset.running).toBe("");
    expect(t.host.querySelector("[data-part=background-text]")?.textContent).toBe("Compiling the Git plugin");
    t.setActivities([activity("a"), activity("b")]);
    expect(t.button.getAttribute("aria-label")).toBe("2 background tasks running");
    expect(t.button.dataset.from).toBe("Papote: 2 background tasks running");
    // What is shown is in the name (WCAG 2.5.3).
    expect(t.host.querySelector("[data-part=background-text]")?.textContent).toBe("2 background tasks");
    t.setActivities([]);
    expect(t.button.hasAttribute("data-running")).toBe(false);
  });

  it("only turns where motion is welcome, and drops its text in a narrow window", () => {
    const t = mount([activity("a")]);
    expect(t.button.className).toContain("motion-safe:data-running:[&_.ui-icon]:animate-[ui-spin_2s_linear_infinite]");
    expect(t.button.className).not.toMatch(/(^|\s)(data-running:)?\[&_\.ui-icon\]:animate-/);
    expect(t.host.querySelector("[data-part=background-text]")?.className).toContain("max-regular:hidden");
  });
});

describe("the tray's popover", () => {
  it("opens on a press, lists each activity, and closes on Escape with focus back on the icon", async () => {
    const now = Date.now();
    const t = mount([
      activity("a", { label: "Cloning a repository", detail: "papote", startedAt: now - 5_000 }),
      activity("b", { source: { kind: "plugin", plugin: "git" }, workspace: "dev", label: "Fetching origin", startedAt: now - 2_000, expectedEndAt: now + 60_000, progress: 0.25 }),
      activity("c", { source: { kind: "plugin", plugin: "wiki" }, workspace: "dev", label: "Indexing", startedAt: now, progress: 0 }),
    ]);
    expect(t.pop()).toBeNull();
    t.button.focus();
    t.button.click();
    await drawn();
    const pop = t.pop();
    expect(pop?.getAttribute("role")).toBe("dialog");
    expect(pop?.getAttribute("aria-label")).toBe("Background tasks");
    expect(t.button.getAttribute("aria-expanded")).toBe("true");
    expect(t.button.getAttribute("aria-controls")).toBe(TRAY_POP_ID);
    expect(pop?.contains(document.activeElement)).toBe(true);
    const rows = [...(pop?.querySelectorAll<HTMLElement>("[data-activity]") ?? [])];
    expect(rows.map((r) => r.dataset.activity)).toEqual(["a", "b", "c"]);
    expect(rows[0]?.textContent).toContain("Cloning a repository");
    expect(rows[0]?.textContent).toContain("papote");
    expect(rows[0]?.textContent).toContain("Papote · ");
    expect(rows[0]?.querySelector('[role="progressbar"]')).toBeNull();
    expect(rows[1]?.textContent).toContain("Git · ");
    expect(rows[1]?.textContent).toMatch(/about .+ left/);
    expect(rows[1]?.dataset.source).toBe("plugin");
    const bar = rows[1]?.querySelector('[role="progressbar"]');
    expect(bar?.getAttribute("aria-valuenow")).toBe("25");
    expect(bar?.getAttribute("aria-valuetext")).toBe("25%");
    expect(bar?.getAttribute("aria-label")).toBe("Fetching origin: progress");
    // A plugin the workspace does not name goes by its id; 0% still draws its bar.
    expect(rows[2]?.textContent).toContain("wiki · ");
    expect(rows[2]?.querySelector('[role="progressbar"]')?.getAttribute("aria-valuenow")).toBe("0");

    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    await drawn();
    expect(t.pop()).toBeNull();
    expect(t.button.getAttribute("aria-expanded")).toBe("false");
    expect(document.activeElement).toBe(t.button);
  });

  it("keeps a row while its activity changes, and drops it when it ends", async () => {
    const now = Date.now();
    const t = mount([activity("a", { startedAt: now, progress: 0.1 }), activity("b", { startedAt: now })]);
    t.button.click();
    await drawn();
    const row = t.pop()?.querySelector('[data-activity="a"]');
    t.setActivities([activity("a", { startedAt: now, progress: 0.6, label: "Almost there" }), activity("b", { startedAt: now })]);
    expect(t.pop()?.querySelector('[data-activity="a"]')).toBe(row);
    expect(row?.textContent).toContain("Almost there");
    expect(row?.querySelector('[role="progressbar"]')?.getAttribute("aria-valuenow")).toBe("60");
    t.setActivities([activity("b", { startedAt: now })]);
    expect(t.pop()?.querySelector('[data-activity="a"]')).toBeNull();
    t.setActivities([]);
    expect(t.pop()?.querySelector("[data-part=background-empty]")?.textContent).toBe("Nothing is running in the background.");
    // A second press closes it.
    t.button.click();
    await drawn();
    expect(t.pop()).toBeNull();
  });

  it("counts the rows' time each second while it is open, and not once closed", async () => {
    const clock = fakeClock(100_000);
    const t = mount([activity("a", { startedAt: 100_000 })], { clock });
    expect(clock.waiting()).toBe(0);
    t.button.click();
    await drawn();
    const meta = () => t.pop()?.querySelector('[data-activity="a"]')?.textContent ?? "";
    expect(meta()).toContain(elapsedText(0));
    clock.advance(3_000);
    expect(meta()).toContain(elapsedText(3_000));
    expect(clock.waiting()).toBe(1);
    t.button.click();
    await drawn();
    expect(clock.waiting()).toBe(0);
  });

  it("says why the activities are not known instead of listing them", async () => {
    const t = mount([], { problem: "Not connected to Papote's backend: its background tasks are not known." });
    t.button.click();
    await drawn();
    expect(t.pop()?.querySelector("[data-part=background-problem]")?.textContent).toContain("Not connected");
    expect(t.pop()?.querySelector("[data-part=background-empty]")).toBeNull();
  });
});

describe("the tray's live region", () => {
  it("is polite, and says a change of the count once it has settled", () => {
    const clock = fakeClock();
    const t = mount([], { clock });
    const live = t.host.querySelector("[data-part=background-live]");
    expect(live?.getAttribute("role")).toBe("status");
    expect(live?.textContent).toBe("");
    t.setActivities([activity("a")]);
    t.setActivities([activity("a"), activity("b")]);
    clock.advance(ANNOUNCE_AFTER_MS);
    expect(live?.textContent).toBe("2 background tasks running");
    t.setActivities([]);
    clock.advance(ANNOUNCE_AFTER_MS);
    expect(live?.textContent).toBe("Background tasks finished");
  });
});

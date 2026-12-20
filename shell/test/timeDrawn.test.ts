// @vitest-environment jsdom
// `Time` drawn many times over (a commit list): a time whose text will not change within a minute
// ("3 days ago") holds no timer of its own; one shared minute clock checks them all, so 200 rows
// run one timer, not 200. A time about to change keeps its own, and every one is still redrawn.

import { createComponent, For } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Time } from "../src/ui/lib/meters/Meters";

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; vi.useRealTimers(); });

const DAY = 86_400_000;

describe("many relative times", () => {
  it("share one minute clock, and are redrawn by it", () => {
    vi.useFakeTimers();
    const now = Date.UTC(2026, 11, 7, 12, 0, 0);
    vi.setSystemTime(now);
    // Each row 90 s short of its next day: on the shared clock at first, its own timer for the last
    // 30 s, then the shared clock again. Two minutes of fake time, not a day of 1,440 ticks x 200 rows.
    const ats = Array.from({ length: 200 }, (_, i) => now - (i + 4) * DAY + 90_000);
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(For, {
      each: ats,
      children: (at: number) => createComponent(Time, { spec: { at, mode: "relative", until: null, done: "", precision: "minute" }, locale: "en" }),
    }), host);
    expect(vi.getTimerCount()).toBe(1);
    const first = host.querySelector("time")?.textContent;
    expect(first).toBe("3d ago");
    vi.advanceTimersByTime(2 * 60_000);
    expect(host.querySelector("time")?.textContent).toBe("4d ago");
    expect(vi.getTimerCount()).toBe(1);
  });

  it("keeps its own timer for a time about to change", () => {
    vi.useFakeTimers();
    const now = Date.UTC(2026, 11, 7, 12, 0, 0);
    vi.setSystemTime(now);
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(Time, { spec: { at: now - 5_000, mode: "relative", until: null, done: "", precision: "minute" }, locale: "en" }), host);
    expect(host.textContent).toBe("5s ago");
    vi.advanceTimersByTime(1_000);
    expect(host.textContent).toBe("6s ago");
  });
});

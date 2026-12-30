// @vitest-environment jsdom
// A conversation that waits for a free process place (its header's `waitingForPlaceSince`), drawn:
// the line of the open conversation (ui/dock/TurnLines.tsx) with its still mark, its time, why and
// where the limit is set, back to thinking once the wait is over; and the list's state chip (Dock.tsx).

import { createComponent, createSignal, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CLAUDE_ANCHOR, processLimitHref } from "../src/state/claudeSettings";
import { PLACE_LABEL, STATE_LABEL, waitsForPlace } from "../src/state/format";
import type { TurnLive, TurnWait } from "../src/state/turn";
import { elapsedText } from "../src/state/turnStrings";
import { StateChip } from "../src/ui/dock/Dock";
import { TurnHead, WaitLine, type TurnView } from "../src/ui/dock/TurnLines";

let dispose: (() => void) | undefined;
beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(1_000_000);
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  vi.useRealTimers();
});

function mount(view: () => JSX.Element): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(view, host);
  return host;
}

const place = (since: number): TurnWait => ({ kind: "place", turn: "t", at: null, head: true, since });
const thinking: TurnWait = { kind: "thinking", turn: "t", at: null, head: true, since: 1_000_000 };

function turnView(live: () => TurnLive): TurnView {
  return { agent: () => "Cook", author: () => "Baker", isHead: () => true, live, done: () => undefined, limitHref: () => processLimitHref("dev") };
}

describe("the line of a turn that waits for a place", () => {
  it("says it waits for a free place and since when, with a mark that stands still", () => {
    const wait = place(1_000_000 - 720_000);
    const host = mount(() => createComponent(WaitLine, { turn: turnView(() => wait), wait }));
    const line = host.querySelector<HTMLElement>('[data-turn-wait="place"]');
    expect(line?.querySelector("p")?.textContent).toBe(`Waiting for a free place · ${elapsedText(720_000)}`);
    expect(line?.textContent).not.toContain("thinking");
    // Its own mark: not the wait's, whose arc draws itself, and nothing in it moves.
    expect(host.querySelector('[data-turn-mark="held"]')).not.toBeNull();
    expect(host.querySelector('[data-turn-mark="wait"]')).toBeNull();
    expect(host.querySelector('[data-turn-mark="held"]')?.innerHTML).not.toContain("animate-");
    expect(host.querySelector('[data-turn-mark="held"]')?.getAttribute("aria-hidden")).toBe("true");
  });

  it("counts the time without announcing each second", () => {
    const wait = place(1_000_000 - 5000);
    const host = mount(() => createComponent(WaitLine, { turn: turnView(() => wait), wait }));
    const timer = host.querySelector<HTMLElement>("[data-place-elapsed]");
    expect(timer?.getAttribute("role")).toBe("timer");
    expect(timer?.getAttribute("aria-live")).toBe("off");
    expect(timer?.textContent).toBe(elapsedText(5000));
    vi.advanceTimersByTime(3000);
    expect(timer?.textContent).toBe(elapsedText(8000));
    expect(host.querySelector("[aria-live]:not([aria-live='off'])")).toBeNull();
  });

  it("says why, and links to where the workspace sets the limit", () => {
    const wait = place(1_000_000);
    const host = mount(() => createComponent(WaitLine, { turn: turnView(() => wait), wait }));
    const why = host.querySelector<HTMLElement>("[data-place-why]");
    expect(why?.textContent).toContain("limit on agent processes running at once is reached");
    const link = why?.querySelector<HTMLAnchorElement>('a[data-link="process-limit"]');
    expect(link?.textContent).toBe("Change the limit in Settings › Workspace › Limits");
    expect(link?.getAttribute("href")).toBe(processLimitHref("dev"));
    expect(processLimitHref("dev")).toMatch(/limits.*#claude-settings$/);
    expect(processLimitHref("dev")).toContain("dev");
    expect(CLAUDE_ANCHOR).toBe("claude-settings");
    expect(processLimitHref(null).endsWith("#claude-settings")).toBe(true);
  });

  it("is back to the thinking line as soon as the wait for a place is over, and to it again", () => {
    const [wait, setWait] = createSignal<TurnWait>(place(1_000_000 - 60_000));
    const host = mount(() => createComponent(WaitLine, { turn: turnView(wait), get wait() { return wait(); } }));
    expect(host.querySelector('[data-turn-wait="place"]')).not.toBeNull();
    setWait(thinking);
    expect(host.querySelector('[data-turn-wait="place"]')).toBeNull();
    expect(host.querySelector('[data-turn-wait="short"]')?.textContent).toBe(`Cook is thinking · ${elapsedText(0)}`);
    expect(host.querySelector('[data-turn-mark="wait"]')).not.toBeNull();
    expect(host.querySelector("[data-place-why]")).toBeNull();
    setWait(place(1_000_000 - 2000));
    expect(host.querySelector('[data-turn-wait="place"] p')?.textContent).toBe(`Waiting for a free place · ${elapsedText(2000)}`);
  });

  it("takes the name line of a reply the wait stands on", () => {
    const live: TurnLive = { kind: "place", turn: "t", at: "a", head: true, since: 1_000_000 - 1000 };
    const host = mount(() => createComponent(TurnHead, { message: "a", turn: turnView(() => live) }));
    expect(host.querySelector('[data-turn-wait="place"]')).not.toBeNull();
    expect(host.querySelector("[data-turn-head]")).toBeNull();
  });
});

describe("a conversation that waits for a place, in a list", () => {
  it("waits only while it is working with the wait in its header", () => {
    expect(waitsForPlace({ state: "working", waitingForPlaceSince: 5 })).toBe(true);
    expect(waitsForPlace({ state: "working" })).toBe(false);
    expect(waitsForPlace({ state: "needs-you", waitingForPlaceSince: 5 })).toBe(false);
    expect(PLACE_LABEL.text).toBe("Waiting for a place");
    expect(PLACE_LABEL.mark).not.toBe(STATE_LABEL.working.mark);
  });

  it("says Waiting for a place in Working's look, its mark still, and Working again after", () => {
    const [waiting, setWaiting] = createSignal(true);
    const host = mount(() => [
      createComponent(StateChip, { state: "working", get waiting() { return waiting(); } }),
      createComponent(StateChip, { state: "working" }),
    ]);
    const [chip, working] = [...host.querySelectorAll<HTMLElement>("[data-state]")];
    if (!chip || !working) throw new Error("no chips");
    expect(chip.title).toBe("Waiting for a place");
    expect(chip.textContent).toBe("◌ Waiting for a place");
    expect(chip.dataset.state).toBe("working");
    expect(chip.dataset.waiting).toBe("place");
    expect(chip.className).toBe(working.className);
    expect(chip.firstElementChild?.getAttribute("aria-hidden")).toBe("true");
    expect(chip.firstElementChild?.className).not.toContain("animate");
    expect(working.firstElementChild?.className).toContain("animate");
    setWaiting(false);
    expect(chip.title).toBe("Working");
    expect(chip.textContent).toBe("◐ Working");
    expect(chip.hasAttribute("data-waiting")).toBe(false);
    expect(chip.firstElementChild?.className).toContain("animate");
  });

  it("keeps the chip of a state that is not working, and of a compaction", () => {
    const host = mount(() => [
      createComponent(StateChip, { state: "needs-you", waiting: true }),
      createComponent(StateChip, { state: "working", waiting: true, compacting: true }),
    ]);
    const [needs, busy] = [...host.querySelectorAll<HTMLElement>("[data-state]")];
    expect(needs?.title).toBe("Needs you");
    expect(needs?.hasAttribute("data-waiting")).toBe(false);
    expect(busy?.title).toBe("Compacting…");
    expect(busy?.hasAttribute("data-waiting")).toBe(false);
  });
});

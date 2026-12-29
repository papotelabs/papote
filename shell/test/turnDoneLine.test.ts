// @vitest-environment jsdom
// A completed turn's time, drawn (ui/dock/TurnLines.tsx): on its name line whether it is the last
// turn or an earlier one, so it does not move when the next turn starts; the done mark on the last
// turn's line alone.

import { createComponent, createSignal, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import { IDLE, type DoneLine } from "../src/state/turn";
import { elapsedText } from "../src/state/turnStrings";
import { TurnHead, type TurnView } from "../src/ui/dock/TurnLines";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function mount(view: () => JSX.Element): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(view, host);
  return host;
}

function turnView(done: () => DoneLine | undefined): TurnView {
  return { agent: () => "Cook", isHead: () => true, live: () => IDLE, done, limitHref: () => "" };
}

describe("a completed turn's name line", () => {
  it("says how long the last turn took, with the done mark", () => {
    const host = mount(() => createComponent(TurnHead, { message: "a", turn: turnView(() => ({ ms: 9000, last: true })) }));
    const line = host.querySelector<HTMLElement>('[data-turn-head="done"]');
    expect(line?.textContent).toBe(`Cook · Done · ${elapsedText(9000)}`);
    expect(line?.querySelector('[data-turn-mark="done"]')).not.toBeNull();
  });

  it("keeps the line in place once the turn is no longer the last, and drops the mark", () => {
    const [done, setDone] = createSignal<DoneLine | undefined>({ ms: 9000, last: true });
    const host = mount(() => createComponent(TurnHead, { message: "a", turn: turnView(done) }));
    setDone({ ms: 9000, last: false });
    const line = host.querySelector<HTMLElement>('[data-turn-head="done"]');
    expect(line?.textContent).toBe(`Cook · Done · ${elapsedText(9000)}`);
    expect(host.querySelector("[data-turn-mark]")).toBeNull();
  });

  it("is the plain name line for a turn that says no time", () => {
    const host = mount(() => createComponent(TurnHead, { message: "a", turn: turnView(() => undefined) }));
    expect(host.querySelector('[data-turn-head="done"]')).toBeNull();
    expect(host.querySelector("[data-turn-head]")?.textContent).toBe("Cook");
  });
});

// @vitest-environment jsdom
// Presses that answer for the person count only when the browser made them, once plugin code has
// run in the window (ui/lib/trustedPress.ts; wiki: Plugin sandbox › The line): a card's buttons,
// Settings and its dialogs. Before any plugin code ran, every press counts. jsdom makes no trusted
// event, so a test's event gets `isTrusted` defined on it.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { notePluginCodeRan, resetPluginCodeRanForTests } from "../src/state/pageViews";
import { consentLayerOn } from "../src/ui/consent/consentMode";
import { Button } from "../src/ui/lib/Button";
import { cardPressRefused, guardSettingsPresses, pressCounts, settingsPressRefused } from "../src/ui/lib/trustedPress";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  resetPluginCodeRanForTests();
});

/** An event a script dispatches (`isTrusted` is false, and jsdom can make no other). */
function event(type: string): Event {
  return new Event(type, { bubbles: true, cancelable: true });
}

/** What the browser hands a handler for the person's own press (`isTrusted` cannot be set on a real event). */
const personal = (target: Element | null = null) => ({ isTrusted: true, type: "click", target, currentTarget: target }) as unknown as Event;

describe("the window once plugin code ran", () => {
  it("keeps the consent layer on after the code ran, until reload", () => {
    expect(consentLayerOn()).toBe(false);
    notePluginCodeRan();
    expect(consentLayerOn()).toBe(true);
  });

  it("counts a script's press only before any plugin code ran", () => {
    expect(pressCounts(event("click"))).toBe(true);
    notePluginCodeRan();
    expect(pressCounts(event("click"))).toBe(false);
    expect(pressCounts(personal())).toBe(true);
  });
});

describe("a card's buttons", () => {
  function mount(onPress: () => void): HTMLButtonElement {
    const host = document.createElement("div");
    const card = document.createElement("div");
    card.dataset.card = "c1";
    const plain = document.createElement("div");
    host.append(card, plain);
    document.body.append(host);
    dispose = render(() => createComponent(Button, { onPress, "data-action": "answer", children: "Allow" }), card);
    const button = card.querySelector("button");
    if (button === null) throw new Error("no button drawn");
    return button;
  }

  it("act on a script's click until plugin code has run, then refuse it", () => {
    const onPress = vi.fn();
    const button = mount(onPress);
    button.dispatchEvent(event("click"));
    expect(onPress).toHaveBeenCalledTimes(1);
    notePluginCodeRan();
    const refused = event("click");
    button.dispatchEvent(refused);
    expect(onPress).toHaveBeenCalledTimes(1);
    expect(refused.defaultPrevented).toBe(true);
  });

  it("never refuse the person's own press", () => {
    notePluginCodeRan();
    const inCard = document.createElement("div");
    inCard.dataset.card = "c";
    const button = document.createElement("button");
    inCard.append(button);
    expect(cardPressRefused(personal(button))).toBe(false);
  });

  it("refuse only inside a card: a bare button keeps answering a script", () => {
    notePluginCodeRan();
    const inCard = document.createElement("div");
    inCard.dataset.card = "c";
    const button = document.createElement("button");
    inCard.append(button);
    const bare = document.createElement("button");
    document.body.append(inCard, bare);
    const click = (to: HTMLElement) => {
      const e = event("click");
      let refused = false;
      to.addEventListener("click", (ev) => { refused = cardPressRefused(ev); }, { once: true });
      to.dispatchEvent(e);
      return refused;
    };
    expect(click(button)).toBe(true);
    expect(click(bare)).toBe(false);
  });
});

describe("Settings and its dialogs", () => {
  function page() {
    const settings = document.createElement("main");
    settings.id = "settings";
    const control = document.createElement("button");
    settings.append(control);
    const dialog = document.createElement("div");
    dialog.dataset.dialog = "delete-level";
    const confirm = document.createElement("button");
    dialog.append(confirm);
    const view = document.createElement("section");
    view.dataset.viewRuntime = "page";
    const own = document.createElement("button");
    view.append(own);
    const elsewhere = document.createElement("button");
    document.body.append(settings, dialog, view, elsewhere);
    return { control, confirm, own, elsewhere };
  }

  it("drop a script's click, change, input and submit before any handler hears it", () => {
    const { control, confirm } = page();
    const controller = new AbortController();
    guardSettingsPresses(controller.signal);
    const heard = vi.fn();
    for (const type of ["click", "change", "input", "submit"]) document.body.addEventListener(type, heard);
    notePluginCodeRan();
    for (const type of ["click", "change", "input", "submit"]) {
      const e = event(type);
      control.dispatchEvent(e);
      expect(e.defaultPrevented).toBe(true);
    }
    confirm.dispatchEvent(event("click"));
    expect(heard).not.toHaveBeenCalled();
    // The person's own press is not the guard's to drop.
    expect(settingsPressRefused(Object.assign(personal(control), { target: control }))).toBe(false);
    controller.abort();
    control.dispatchEvent(event("click"));
    expect(heard).toHaveBeenCalledTimes(1);
  });

  it("let a script press anything before plugin code ran, and anything else than Settings and dialogs", () => {
    const { control, own, elsewhere } = page();
    const aimed = (to: Element) => {
      let refused = false;
      to.addEventListener("click", (e) => { refused = settingsPressRefused(e); }, { once: true });
      to.dispatchEvent(event("click"));
      return refused;
    };
    expect(aimed(control)).toBe(false);
    notePluginCodeRan();
    expect(aimed(control)).toBe(true);
    expect(aimed(elsewhere)).toBe(false);
    expect(aimed(own)).toBe(false);
    // An event aimed at nothing in the page is not Settings'.
    expect(settingsPressRefused(event("click"))).toBe(false);
  });
});

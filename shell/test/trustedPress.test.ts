// @vitest-environment jsdom
// Presses that answer for the person count only when they are the person's, once plugin code has
// run in the window (api/trustedInput.ts, ui/lib/trustedPress.ts; wiki: Plugin sandbox › The line).
// jsdom makes no trusted event: `trustEventsForTests` tells the recorder which dispatched events
// stand for the person's, as the browser's `isTrusted` does in the app.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { PRESS_WINDOW_MS, asOwnEdit, dispatchOwn, personActedFor, personPressedFor, pressCounts, trustEventsForTests } from "../src/api/trustedInput";
import { notePluginCodeRan, resetPluginCodeRanForTests } from "../src/state/pageViews";
import { consentLayerOn } from "../src/ui/consent/consentMode";
import { Button } from "../src/ui/lib/Button";
import { guardZonePresses, pressRefused, zonePressRefused } from "../src/ui/lib/trustedPress";

let clock = 1000;
/** The events the person makes; any other dispatched event is a script's. */
const persons = new WeakSet<Event>();
let dispose: (() => void) | undefined;
const guards: AbortController[] = [];

beforeEach(() => {
  clock = 1000;
  trustEventsForTests((e) => persons.has(e), () => clock);
});

afterEach(() => {
  for (const g of guards.splice(0)) g.abort();
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  resetPluginCodeRanForTests();
  trustEventsForTests(null);
});

/** The zones' guard on the document, ended after the test whatever happens. */
function guardZones(): AbortController {
  const controller = new AbortController();
  guards.push(controller);
  guardZonePresses(controller.signal);
  return controller;
}

/**
 * The end of the task a script's event was dispatched in: the person's next press comes in a task
 * of its own, after what the browser fired in the script's wake.
 */
const nextTask = () => new Promise<void>((resolve) => { setTimeout(resolve, 0); });

/** An event a script dispatches. */
function scripted(type: string): Event {
  return new Event(type, { bubbles: true, cancelable: true, composed: true });
}

/** An event the person makes (the browser dispatches it with `isTrusted`). */
function personal(type: string): Event {
  const e = scripted(type);
  persons.add(e);
  return e;
}

/** `el` and its kin in a zone: `[data-card]` unless said otherwise. */
function inZone(zone: Record<string, string> = { "data-card": "c1" }): { zone: HTMLElement; button: HTMLButtonElement; field: HTMLInputElement } {
  const host = document.createElement("div");
  for (const [k, v] of Object.entries(zone)) host.setAttribute(k, v);
  const button = document.createElement("button");
  const field = document.createElement("input");
  host.append(button, field);
  document.body.append(host);
  return { zone: host, button, field };
}

/** What a handler gets when page code calls it straight (`btn.$$click({...})`): no event at all. */
const madeUp = (target: Element) => ({ isTrusted: true, type: "click", target, currentTarget: target, preventDefault() { /* nothing */ } });

/** The event `el` hears for `e` dispatched on it, judged by `pressCounts` as a handler on `on` would. */
function judged(el: Element, e: Event, on?: Element): boolean {
  const heard: { counts: boolean | null } = { counts: null };
  el.addEventListener(e.type, (ev) => { heard.counts = pressCounts(ev, on); }, { once: true });
  el.dispatchEvent(e);
  if (heard.counts === null) throw new Error("not heard");
  return heard.counts;
}

describe("the window once plugin code ran", () => {
  it("keeps the consent layer on after the code ran, until reload", () => {
    expect(consentLayerOn()).toBe(false);
    notePluginCodeRan();
    expect(consentLayerOn()).toBe(true);
  });

  it("counts every press before any plugin code ran, and only the person's after", async () => {
    const { button } = inZone();
    expect(judged(button, scripted("click"))).toBe(true);
    expect(pressCounts(madeUp(button))).toBe(true);
    notePluginCodeRan();
    expect(judged(button, scripted("click"))).toBe(false);
    expect(pressCounts(madeUp(button), button)).toBe(false);
    expect(pressCounts({ isTrusted: true })).toBe(false);
    await nextTask();
    expect(judged(button, personal("click"), button)).toBe(true);
  });

  it("does not count the person's real press handed to another control's handler", () => {
    notePluginCodeRan();
    const { button } = inZone();
    const other = document.createElement("button");
    button.parentElement?.append(other);
    let real: Event | null = null;
    button.addEventListener("click", (e) => { real = e; }, { once: true });
    button.dispatchEvent(personal("click"));
    expect(real).not.toBeNull();
    expect(pressCounts(real, button)).toBe(true);
    expect(pressCounts(real, other)).toBe(false);
  });
});

describe("what the browser fires for a script", () => {
  beforeEach(() => { notePluginCodeRan(); });

  it("counts an input or change only after the person's gesture in the same zone, within the window", () => {
    const card = inZone();
    const settings = inZone({ id: "settings" });
    expect(judged(card.field, personal("change"))).toBe(false);
    card.field.dispatchEvent(personal("keydown"));
    expect(judged(card.field, personal("input"))).toBe(true);
    expect(judged(settings.field, personal("change"))).toBe(false);
    clock += PRESS_WINDOW_MS + 1;
    expect(judged(card.field, personal("input"))).toBe(false);
  });

  it("counts a submit only during the person's gesture in its zone, never a later requestSubmit", async () => {
    const { zone, button } = inZone();
    const form = document.createElement("form");
    zone.append(form);
    button.dispatchEvent(personal("click"));
    expect(judged(form, personal("submit"))).toBe(true);
    // The gesture's task is over: a script's requestSubmit() now is not the person's.
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(judged(form, personal("submit"))).toBe(false);
  });

  it("records nothing the browser fires while a script's own event is dispatched (a label's forwarded click)", () => {
    const { button, zone } = inZone();
    const label = document.createElement("label");
    zone.append(label);
    let forwarded: Event | null = null;
    label.addEventListener("click", () => {
      forwarded = personal("click");
      button.dispatchEvent(forwarded);
    }, { once: true });
    label.dispatchEvent(scripted("click"));
    expect(forwarded).not.toBeNull();
    expect(pressCounts(forwarded, button)).toBe(false);
    expect(personPressedFor({ kind: "zone" })).toBe(false);
  });
});

describe("the shell's own events for the person's press", () => {
  beforeEach(() => { notePluginCodeRan(); });

  it("counts a click() or dispatch the shell makes inside the person's press, in the same zone", () => {
    const { button, field } = inZone();
    const elsewhere = inZone({ id: "settings" });
    let inner: boolean | null = null;
    let away: boolean | null = null;
    button.addEventListener("click", () => {
      inner = judged(field, scripted("change"));
      away = judged(elsewhere.button, scripted("click"));
    }, { once: true });
    button.dispatchEvent(personal("click"));
    expect(inner).toBe(true);
    expect(away).toBe(false);
  });

  it("counts a menu's paste or spelling fix after the person's press, and refuses it without one", async () => {
    const { field } = inZone({ id: "settings" });
    const fallback = () => {
      let counts: boolean | null = null;
      field.addEventListener("input", (e) => { counts = pressCounts(e); }, { once: true });
      dispatchOwn(field, scripted("input"));
      return counts;
    };
    const edit = () => asOwnEdit(field, () => judged(field, personal("input")));
    expect(edit()).toBe(false);
    expect(fallback()).toBe(false);
    await nextTask();
    const menu = inZone({ role: "menu" });
    menu.button.dispatchEvent(personal("click"));
    expect(edit()).toBe(true);
    expect(fallback()).toBe(true);
  });
});

describe("the press a request needs", () => {
  it("is any before plugin code ran; after, a recent gesture in a zone, outside the plugin views", () => {
    expect(personPressedFor({ kind: "zone" })).toBe(true);
    notePluginCodeRan();
    expect(personPressedFor({ kind: "zone" })).toBe(false);
    const view = document.createElement("section");
    view.dataset.viewRuntime = "page";
    view.dataset.plugin = "json-editor";
    const inView = document.createElement("button");
    view.append(inView);
    const inCard = inZone();
    inCard.zone.append(view);
    inView.dispatchEvent(personal("pointerdown"));
    expect(personPressedFor({ kind: "zone" })).toBe(false);
    expect(personPressedFor({ kind: "anywhere", plugin: "json-editor" })).toBe(true);
    expect(personPressedFor({ kind: "anywhere", plugin: "git" })).toBe(false);
    inCard.button.dispatchEvent(personal("keydown"));
    expect(personPressedFor({ kind: "zone" })).toBe(true);
    clock += PRESS_WINDOW_MS + 1;
    expect(personPressedFor({ kind: "zone" })).toBe(false);
  });

  it("lets a command the person ran count for its plugin, whether plugin code ran or not", () => {
    expect(personActedFor("screenshot", 1000)).toBe(false);
    const bare = document.createElement("button");
    document.body.append(bare);
    bare.dispatchEvent(personal("keydown"));
    expect(personActedFor("screenshot", 1000)).toBe(true);
    clock += 1001;
    expect(personActedFor("screenshot", 1000)).toBe(false);
  });
});

describe("a library button in a zone", () => {
  function mount(onPress: () => void, zone: Record<string, string> = { "data-card": "c1" }): HTMLButtonElement {
    const host = document.createElement("div");
    for (const [k, v] of Object.entries(zone)) host.setAttribute(k, v);
    document.body.append(host);
    dispose = render(() => createComponent(Button, { onPress, "data-action": "answer", children: "Allow" }), host);
    const button = host.querySelector("button");
    if (button === null) throw new Error("no button drawn");
    return button;
  }

  /** Solid's delegated handler, as page code reaches it on the element. */
  function handlerOf(button: HTMLButtonElement): (e: unknown) => void {
    const handler: unknown = (button as unknown as Record<string, unknown>).$$click;
    if (typeof handler !== "function") throw new Error("no delegated click handler");
    return (e) => { (handler as (e: unknown) => void).call(button, e); };
  }

  it("does nothing when page code calls its handler with a made-up event, and answers the person", async () => {
    const onPress = vi.fn();
    const button = mount(onPress);
    notePluginCodeRan();
    handlerOf(button)(madeUp(button));
    button.dispatchEvent(scripted("click"));
    expect(onPress).not.toHaveBeenCalled();
    await nextTask();
    button.dispatchEvent(personal("click"));
    expect(onPress).toHaveBeenCalledTimes(1);
  });

  it("answers a made-up press outside the zones and before plugin code ran (the request's own check still holds)", () => {
    const onPress = vi.fn();
    const button = mount(onPress, {});
    handlerOf(button)(madeUp(button));
    notePluginCodeRan();
    handlerOf(button)(madeUp(button));
    expect(onPress).toHaveBeenCalledTimes(2);
    expect(pressRefused(madeUp(button), undefined)).toBe(false);
  });
});

describe("the guard on the zones", () => {
  function page() {
    const settings = inZone({ id: "settings" });
    const dialog = inZone({ "data-dialog": "delete-level" });
    const menu = inZone({ role: "menu" });
    const view = document.createElement("section");
    view.dataset.viewRuntime = "page";
    const own = document.createElement("button");
    view.append(own);
    settings.zone.append(view);
    const elsewhere = document.createElement("button");
    document.body.append(elsewhere);
    return { settings, dialog, menu, own, elsewhere };
  }

  it("drops a script's press, key, menu and field events before any handler hears them, and lets the person's through", async () => {
    const { settings, dialog, menu } = page();
    const controller = guardZones();
    const heard = vi.fn();
    const types = ["click", "contextmenu", "keydown", "beforeinput", "input", "change", "submit"];
    for (const type of types) document.body.addEventListener(type, heard);
    notePluginCodeRan();
    for (const type of types) {
      const e = scripted(type);
      settings.button.dispatchEvent(e);
      expect(e.defaultPrevented).toBe(true);
    }
    dialog.button.dispatchEvent(scripted("click"));
    menu.button.dispatchEvent(scripted("click"));
    expect(heard).not.toHaveBeenCalled();
    await nextTask();
    settings.button.dispatchEvent(personal("click"));
    expect(heard).toHaveBeenCalledTimes(1);
    controller.abort();
    settings.button.dispatchEvent(scripted("click"));
    expect(heard).toHaveBeenCalledTimes(2);
  });

  it("lets a script press anything before plugin code ran, and anything outside the zones or in a plugin's view", () => {
    const { settings, own, elsewhere } = page();
    const aimed = (to: Element) => {
      let refused = false;
      to.addEventListener("click", (e) => { refused = zonePressRefused(e); }, { once: true });
      to.dispatchEvent(scripted("click"));
      return refused;
    };
    expect(aimed(settings.button)).toBe(false);
    notePluginCodeRan();
    expect(aimed(settings.button)).toBe(true);
    expect(aimed(elsewhere)).toBe(false);
    expect(aimed(own)).toBe(false);
    // An event aimed at nothing in the page is no zone's.
    expect(zonePressRefused(scripted("click"))).toBe(false);
  });

  it("keeps ordinary use: Enter on a field submits its form, a label forwards the person's click, a file picker opens", () => {
    const { settings } = page();
    guardZones();
    notePluginCodeRan();
    const form = document.createElement("form");
    const submitted = vi.fn((e: Event) => { e.preventDefault(); });
    form.addEventListener("submit", submitted);
    settings.zone.append(form);
    const field = document.createElement("input");
    form.append(field);
    field.addEventListener("keydown", () => { form.dispatchEvent(personal("submit")); }, { once: true });
    field.dispatchEvent(personal("keydown"));
    expect(submitted).toHaveBeenCalledTimes(1);
    // The browser's own click on the control a label names, for the person's click on the label.
    const picker = document.createElement("input");
    picker.type = "file";
    const opened = vi.fn();
    picker.addEventListener("click", opened);
    settings.zone.append(picker);
    settings.button.addEventListener("click", () => { picker.click(); }, { once: true });
    settings.button.dispatchEvent(personal("click"));
    expect(opened).toHaveBeenCalledTimes(1);
  });
});

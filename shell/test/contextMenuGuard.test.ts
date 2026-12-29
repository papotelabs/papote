// @vitest-environment jsdom
// The shell's right-click listener (ui/lib/contextMenuListener.ts) opens no menu for a script's
// right-click or Menu key once plugin code shares the window: a menu opened under the pointer could
// catch the person's next press. The person's own still opens it.

import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { trustEventsForTests } from "../src/api/trustedInput";
import { notePluginCodeRan, resetPluginCodeRanForTests } from "../src/state/pageViews";
import { setMenuOpener, startContextMenus } from "../src/ui/lib/contextMenuListener";

const persons = new WeakSet<Event>();
const opener = vi.fn();

beforeAll(() => {
  startContextMenus(false);
  setMenuOpener(opener);
});
beforeEach(() => { trustEventsForTests((e) => persons.has(e)); });
afterEach(() => {
  trustEventsForTests(null);
  resetPluginCodeRanForTests();
  opener.mockClear();
  document.body.innerHTML = "";
});

function target(): HTMLElement {
  const el = document.createElement("div");
  el.tabIndex = 0;
  document.body.append(el);
  return el;
}

function rightClick(el: Element, person: boolean): Event {
  const e = new MouseEvent("contextmenu", { bubbles: true, cancelable: true, composed: true });
  if (person) persons.add(e);
  el.dispatchEvent(e);
  return e;
}

function menuKey(el: HTMLElement, person: boolean): void {
  el.focus();
  const e = new KeyboardEvent("keydown", { key: "ContextMenu", bubbles: true, cancelable: true, composed: true });
  if (person) persons.add(e);
  el.dispatchEvent(e);
}

const nextTask = () => new Promise<void>((resolve) => { setTimeout(resolve, 0); });

describe("the shell's menus once plugin code ran", () => {
  it("open for any right-click before plugin code ran", () => {
    rightClick(target(), false);
    expect(opener).toHaveBeenCalledTimes(1);
  });

  it("open nothing for a script's right-click or Menu key, and still for the person's", async () => {
    notePluginCodeRan();
    const el = target();
    const e = rightClick(el, false);
    expect(e.defaultPrevented).toBe(true);
    menuKey(el, false);
    expect(opener).not.toHaveBeenCalled();
    await nextTask();
    rightClick(el, true);
    expect(opener).toHaveBeenCalledTimes(1);
    await nextTask();
    menuKey(el, true);
    expect(opener).toHaveBeenCalledTimes(2);
  });
});

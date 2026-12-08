// @vitest-environment jsdom
// The log's find bar (wiki: Log widget, "Find and filter"): F3 and Shift F3 move one match per
// press, from the query field (where the field's handler and the bar's both saw it) and from the
// bar's buttons alike; Enter in the field moves one too.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import { FIND_CLOSED } from "../src/log/finder";
import { LogFindBar } from "../src/log/LogFindBar";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function mount(): { bar: HTMLElement; field: HTMLInputElement; goes: boolean[] } {
  const goes: boolean[] = [];
  const root = document.createElement("div");
  document.body.append(root);
  dispose = render(() => createComponent(LogFindBar, {
    state: { ...FIND_CLOSED, open: true, query: "err" },
    invalid: false,
    total: 12,
    overflow: false,
    current: 0,
    locale: "en",
    queryRef: () => undefined,
    onQuery: () => undefined,
    onOption: () => undefined,
    onGo: (forward: boolean) => { goes.push(forward); },
    onClose: () => undefined,
  }), root);
  const bar = root.querySelector<HTMLElement>("[data-log-find-bar]");
  const field = root.querySelector<HTMLInputElement>("[data-log-find-query]");
  if (!bar || !field) throw new Error("the find bar is not drawn");
  return { bar, field, goes };
}

const press = (el: Element, key: string, shiftKey = false) => {
  el.dispatchEvent(new KeyboardEvent("keydown", { key, shiftKey, bubbles: true, cancelable: true }));
};

describe("the log's find bar keys", () => {
  it("moves one match per F3 or Shift F3 in the query field", () => {
    const { field, goes } = mount();
    press(field, "F3");
    expect(goes).toEqual([true]);
    press(field, "F3", true);
    expect(goes).toEqual([true, false]);
  });

  it("moves one match per F3 on a button of the bar, and per Enter in the field", () => {
    const { bar, field, goes } = mount();
    const toggle = bar.querySelector("[data-log-find-option='wholeWord']");
    if (!toggle) throw new Error("no whole-word toggle");
    press(toggle, "F3");
    expect(goes).toEqual([true]);
    press(field, "Enter");
    expect(goes).toEqual([true, true]);
  });
});

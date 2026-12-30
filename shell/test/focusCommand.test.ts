// @vitest-environment jsdom
// The person's key that ran a plugin's command lets that plugin's views move the focus a moment,
// whichever of its roots (src/ui/lib/focusGate.ts, noteCommandKey): the Git Review screen's `/`,
// pressed in the tab's diff, focuses the filter field of its pane. Never another plugin's view,
// never a card or a status item, never once the person moved to a text field. And a field whose
// `autoFocus` turns on again once drawn is focused as when inserted (ui/lib/fields.tsx).

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it } from "vitest";
import { TextField } from "../src/ui/lib/fields";
import { forgetGesture, GESTURE_MS, noteCommandKey, viewMayFocus } from "../src/ui/lib/focusGate";

/** A plugin view's frame and root, as RemoteView draws them, inside `place`. */
function viewIn(place: Element, plugin: string): HTMLElement {
  const frame = document.createElement("div");
  frame.dataset.plugin = plugin;
  frame.dataset.view = "views/v.ts";
  const root = document.createElement("section");
  frame.append(root);
  place.append(frame);
  return root;
}

/** The Review screen: the tab's view with its diff text, the pane's view with its filter; the Composer. */
function page() {
  document.body.innerHTML = '<textarea id="composer"></textarea><main id="work-area" data-slot="shell.tab"></main><section id="tab-pane" data-pane="git:review"></section><footer id="status"></footer>';
  const tab = viewIn(document.getElementById("work-area") as HTMLElement, "git");
  const diff = document.createElement("button");
  tab.append(diff);
  const pane = viewIn(document.getElementById("tab-pane") as HTMLElement, "git");
  const filter = document.createElement("input");
  pane.append(filter);
  return { tab, diff, pane, filter, composer: document.getElementById("composer") as HTMLTextAreaElement };
}

beforeAll(() => {
  // jsdom lays nothing out: a connected field has a box.
  HTMLInputElement.prototype.getClientRects = function getClientRects(this: HTMLInputElement) {
    return (this.isConnected ? [new DOMRect(0, 0, 100, 20)] : []) as unknown as DOMRectList;
  };
});
beforeEach(() => { forgetGesture(); });
afterEach(() => { document.body.innerHTML = ""; });

describe("a plugin's command run by the person's key", () => {
  it("lets the plugin's pane take the focus from its tab's view, for a moment only", () => {
    const { diff, pane, filter } = page();
    diff.focus();
    expect(viewMayFocus(filter, pane)).toBe(false);
    noteCommandKey("git");
    expect(viewMayFocus(filter, pane)).toBe(true);
    noteCommandKey("git", performance.now() - GESTURE_MS - 1);
    expect(viewMayFocus(filter, pane)).toBe(false);
  });

  it("does not let another plugin's view take it", () => {
    const { diff } = page();
    const other = viewIn(document.getElementById("tab-pane") as HTMLElement, "files");
    const field = document.createElement("input");
    other.append(field);
    diff.focus();
    noteCommandKey("git");
    expect(viewMayFocus(field, other)).toBe(false);
  });

  it("does not let the plugin's card or status item take it", () => {
    const { diff } = page();
    const status = viewIn(document.getElementById("status") as HTMLElement, "git");
    const field = document.createElement("input");
    status.append(field);
    diff.focus();
    noteCommandKey("git");
    expect(viewMayFocus(field, status)).toBe(false);
  });

  it("leaves the focus in the Composer the person moved to since, not in a button", () => {
    const { diff, pane, filter, composer } = page();
    diff.focus();
    noteCommandKey("git");
    composer.focus();
    expect(viewMayFocus(filter, pane)).toBe(false);
    const button = document.createElement("button");
    document.body.append(button);
    button.focus();
    expect(viewMayFocus(filter, pane)).toBe(true);
  });
});

describe("a text field's autoFocus turned on again", () => {
  it("focuses the field already drawn, under the same rule: the pane's filter after the command's key", async () => {
    const { diff, pane } = page();
    const [auto, setAuto] = createSignal(false);
    const host = document.createElement("div");
    pane.append(host);
    const dispose = render(() => createComponent(TextField, { label: "Filter", get autoFocus() { return auto(); }, focusRoot: () => pane }), host);
    const field = host.querySelector("input");
    if (field === null) throw new Error("no field");
    diff.focus();
    noteCommandKey("git");
    setAuto(true);
    await new Promise((resolve) => requestAnimationFrame(resolve));
    expect(document.activeElement).toBe(field);
    dispose();
  });
});

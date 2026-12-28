// @vitest-environment jsdom
// Settings' breadcrumb: a crumb with a way back of the page's own (the preset editor's) takes only
// a plain click; a Ctrl, Cmd, Shift, Alt or middle click, or one already handled, is the browser's.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { SettingsCrumbs } from "../src/ui/settings/SettingsCrumbs";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

describe("a crumb with a way back of the page's own", () => {
  it("takes a plain click and leaves a modified or handled one to the browser", () => {
    const onPress = vi.fn();
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(SettingsCrumbs, {
      label: "Breadcrumb", here: "Edit", trail: [{ label: "Prepared conversations", href: "/settings/x", onPress, action: "preset-back" }],
    }), host);
    const link = host.querySelector<HTMLAnchorElement>('[data-action="preset-back"]');
    // Whether the crumb took the click, read last (after the shell's delegated handler); then jsdom is kept from following it.
    let taken = false;
    const keep = (e: Event) => { taken = e.defaultPrevented; e.preventDefault(); };
    window.addEventListener("click", keep);
    const click = (init: MouseEventInit, handled = false) => {
      const e = new MouseEvent("click", { bubbles: true, cancelable: true, ...init });
      if (handled) e.preventDefault();
      link?.dispatchEvent(e);
      return taken;
    };
    for (const init of [{ ctrlKey: true }, { metaKey: true }, { shiftKey: true }, { altKey: true }, { button: 1 }]) {
      expect(click(init)).toBe(false);
    }
    click({}, true);
    expect(onPress).not.toHaveBeenCalled();
    expect(click({})).toBe(true);
    expect(onPress).toHaveBeenCalledTimes(1);
    window.removeEventListener("click", keep);
  });
});

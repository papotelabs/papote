// @vitest-environment jsdom
// The top bar's search field (ui/keys/SearchField.tsx): drawn as a field, a button that opens the
// palette; its words and the palette's key as bound now, both in its accessible name (no separate
// label, which would fail WCAG's label-in-name), and `aria-expanded` while the palette is open.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import { keyLabel, onMac } from "../src/plugins/keys";
import { closePalette, paletteOpen } from "../src/state/palette";
import { SearchField } from "../src/ui/keys/SearchField";

let dispose: (() => void) | undefined;
afterEach(() => {
  closePalette();
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function mount(): HTMLButtonElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(SearchField, {}), host);
  return host.querySelector<HTMLButtonElement>('[data-part="bar-search"]') as HTMLButtonElement;
}

describe("the top bar's search field", () => {
  it("shows its words and the palette's key, its name being what it shows", () => {
    const field = mount();
    const key = keyLabel("Mod+K", onMac());
    expect(field.tagName).toBe("BUTTON");
    expect(field.querySelector("kbd")?.textContent).toBe(key);
    expect(field.textContent).toBe(`Search or run a command${key}`);
    expect(field.hasAttribute("aria-label")).toBe(false);
    expect(field.title).toContain(key);
    expect(field.getAttribute("aria-haspopup")).toBe("dialog");
  });

  it("opens the palette, saying so", () => {
    const field = mount();
    expect(field.getAttribute("aria-expanded")).toBe("false");
    field.click();
    expect(paletteOpen()).toBe(true);
    expect(field.getAttribute("aria-expanded")).toBe("true");
  });
});

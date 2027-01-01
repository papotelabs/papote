// @vitest-environment jsdom
// A list box option's toggle (ui/lib/Listbox.tsx; Git's favourite branches): no control inside the
// option (QA: axe nested-interactive on the branch switcher), yet reached from the keyboard, as
// Shift+Enter on the option, which its description names; a click on the star presses it too.
// Neither is the option's choice.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Listbox } from "../src/ui/lib/Listbox";

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const OPTIONS = [
  { value: "main", label: "main", toggle: { label: "Add main to favorites", pressed: false, icon: "star" } },
  { value: "dev", label: "dev", toggle: { label: "Remove dev from favorites", pressed: true, icon: "star" } },
  { value: "old", label: "old" },
];

function mount(onToggle = vi.fn(), onChange = vi.fn()) {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(Listbox, { label: "Branches", value: "main", options: OPTIONS, onChange, onOptionToggle: onToggle }), host);
  const options = [...host.querySelectorAll<HTMLElement>("[role=option]")];
  return { host, options, onToggle, onChange };
}
const key = (el: Element, k: string, shiftKey = false) => el.dispatchEvent(new KeyboardEvent("keydown", { key: k, shiftKey, bubbles: true, cancelable: true }));

describe("a list box option's toggle", () => {
  it("holds no control, and the option names it and its key", () => {
    const { options } = mount();
    expect(options.every((o) => o.querySelector("button, [tabindex='0'] [tabindex], a, input") === null)).toBe(true);
    const star = options[0]?.querySelector("[data-toggle]");
    expect(star?.getAttribute("aria-hidden")).toBe("true");
    expect(star?.hasAttribute("tabindex")).toBe(false);
    const described = document.getElementById(options[0]?.getAttribute("aria-describedby") ?? "");
    expect(described?.textContent).toBe("Add main to favorites: Shift+Enter");
    expect(options[0]?.getAttribute("aria-keyshortcuts")).toBe("Shift+Enter");
    expect(options[1]?.querySelector("[data-toggle]")?.hasAttribute("data-pressed")).toBe(true);
    // An option with no toggle says nothing of one.
    expect(options[2]?.hasAttribute("aria-describedby")).toBe(false);
    expect(options[2]?.querySelector("[data-toggle]")).toBeNull();
  });

  it("is pressed by Shift+Enter on the focused option, which Enter alone chooses", () => {
    const { options, onToggle, onChange } = mount();
    options[0]?.focus();
    key(options[0] ?? document.body, "Enter", true);
    expect(onToggle).toHaveBeenCalledWith("main", true);
    expect(onChange).not.toHaveBeenCalled();
    key(options[0] ?? document.body, "Enter");
    expect(onChange).toHaveBeenCalledWith("main");
  });

  it("is pressed by a click on the star, which is not the choice", () => {
    const { options, onToggle, onChange } = mount();
    options[1]?.querySelector<HTMLElement>("[data-toggle]")?.click();
    expect(onToggle).toHaveBeenCalledWith("dev", false);
    expect(onChange).not.toHaveBeenCalled();
  });

  it("ignores Shift+Enter on an option with no toggle, choosing it as Enter does", () => {
    const { options, onToggle, onChange } = mount();
    options[2]?.focus();
    key(options[2] ?? document.body, "ArrowDown");
    options[2]?.focus();
    key(options[2] ?? document.body, "Enter", true);
    expect(onToggle).not.toHaveBeenCalled();
    expect(onChange).toHaveBeenCalledWith("old");
  });
});

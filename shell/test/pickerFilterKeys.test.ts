// @vitest-environment jsdom
// `ui-picker`'s filter field (ui/lib/nav/Picker.tsx) hands the list its keys (QA: in Git's Compare
// picker, ArrowDown and Enter in the field did nothing): ArrowDown moves to the list's option, Enter
// after a filter picks the first match and closes the popover; with no filter Enter picks nothing.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Picker } from "../src/ui/lib/nav/Picker";

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const OPTIONS = [{ value: "dev", label: "dev" }, { value: "main", label: "main" }, { value: "topic", label: "topic" }];

function openPicker(onChange: (v: string) => void, value?: string): HTMLInputElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(Picker, { label: "Compare", value, options: OPTIONS, filter: true, onChange }), host);
  host.querySelector("button")?.click();
  const input = document.body.querySelector<HTMLInputElement>("input");
  if (!input) throw new Error("no filter field");
  return input;
}
const type = (input: HTMLInputElement, text: string) => {
  input.value = text;
  input.dispatchEvent(new InputEvent("input", { bubbles: true }));
};
const key = (el: Element, k: string) => el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }));

describe("a picker's filter field", () => {
  it("moves to the first match on ArrowDown", () => {
    const input = openPicker(vi.fn());
    type(input, "ma");
    input.focus();
    expect(key(input, "ArrowDown")).toBe(false);
    expect(document.activeElement?.getAttribute("data-value")).toBe("main");
  });

  it("moves to the chosen option when the filter still shows it", () => {
    const input = openPicker(vi.fn(), "topic");
    input.focus();
    key(input, "ArrowDown");
    expect(document.activeElement?.getAttribute("data-value")).toBe("topic");
  });

  it("picks the first match on Enter, and the popover closes", () => {
    const onChange = vi.fn();
    const input = openPicker(onChange);
    type(input, "ma");
    key(input, "Enter");
    expect(onChange).toHaveBeenCalledWith("main");
    expect(document.body.querySelector("[role=listbox]")).toBeNull();
  });

  it("picks the first match on Enter, not the option chosen before, even when that one is still shown", () => {
    const onChange = vi.fn();
    const input = openPicker(onChange, "topic");
    type(input, "i");
    key(input, "Enter");
    // "main" and "topic" match "i": the first one shown is picked.
    expect(onChange).toHaveBeenCalledWith("main");
  });

  it("lands on the first match after the arrows moved elsewhere before the filter changed", () => {
    const input = openPicker(vi.fn());
    input.focus();
    key(input, "ArrowDown");
    const dev = document.activeElement;
    if (dev) key(dev, "ArrowDown");
    key(dev ?? document.body, "ArrowDown");
    input.focus();
    type(input, "ma");
    key(input, "ArrowDown");
    expect(document.activeElement?.getAttribute("data-value")).toBe("main");
  });

  it("picks nothing on Enter before a filter, nor when nothing matches", () => {
    const onChange = vi.fn();
    const input = openPicker(onChange);
    expect(key(input, "Enter")).toBe(true);
    type(input, "zzz");
    key(input, "Enter");
    key(input, "ArrowDown");
    expect(onChange).not.toHaveBeenCalled();
    expect(document.activeElement).not.toBe(document.body.querySelector("[role=option]"));
  });
});

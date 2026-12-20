// @vitest-environment jsdom
// `ui-picker` with a filter (ui/lib/nav/Picker.tsx): a query that matches no option says "Nothing
// matches" under the field, as `ui-multi-picker` does, instead of an empty popover. And a text
// field's value or placeholder longer than the field ends with an ellipsis (ui/lib/fieldLook.ts).

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { TextField } from "../src/ui/lib/fields";
import { FORM_EN } from "../src/ui/lib/formStrings";
import { Picker } from "../src/ui/lib/nav/Picker";

let dispose: (() => void) | undefined;
// The popover follows its anchor's size (overlay.ts).
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function mount(draw: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => draw() as Element, host);
  return host;
}
const type = (input: HTMLInputElement, text: string) => {
  input.value = text;
  input.dispatchEvent(new InputEvent("input", { bubbles: true }));
};
const OPTIONS = [{ value: "main", label: "main" }, { value: "dev", label: "dev" }];
const note = () => document.body.querySelector('[data-part="picker-no-match"]');
const options = () => [...document.body.querySelectorAll("[role=option]")].map((o) => o.textContent.trim());

function openPicker(filter: boolean): HTMLInputElement | null {
  const host = mount(() => createComponent(Picker, { label: "Branch", value: "dev", options: OPTIONS, filter }));
  host.querySelector("button")?.click();
  return document.body.querySelector<HTMLInputElement>("input");
}

describe("a picker's filter", () => {
  it("says when nothing matches, and stops saying it once something does", () => {
    const input = openPicker(true);
    if (!input) throw new Error("no filter field");
    expect(options()).toHaveLength(2);
    expect(note()).toBeNull();
    type(input, "zzz");
    expect(options()).toEqual([]);
    expect(note()?.textContent).toBe(FORM_EN.noMatch);
    // Under the filter field, above the list.
    expect(note()?.compareDocumentPosition(input)).toBe(Node.DOCUMENT_POSITION_PRECEDING);
    type(input, "ma");
    expect(note()).toBeNull();
    expect(options()).toHaveLength(1);
  });

  it("draws neither a field nor the line without a filter", () => {
    expect(openPicker(false)).toBeNull();
    expect(options()).toHaveLength(2);
    expect(note()).toBeNull();
  });
});

describe("a text field longer than its text's room", () => {
  const classesOf = (host: HTMLElement) => [...(host.querySelector("input")?.classList ?? [])];

  it("ends its value and its placeholder with an ellipsis, plain or in a search box", () => {
    for (const search of [false, true]) {
      const host = mount(() => createComponent(TextField, { label: "Filter", labelHidden: true, placeholder: "Search by command, id or key", search }));
      expect(classesOf(host), String(search)).toEqual(expect.arrayContaining(["ui-text-field", "text-ellipsis", "placeholder:text-ellipsis"]));
    }
  });
});

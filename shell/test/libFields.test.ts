// @vitest-environment jsdom
// The library's form fields, drawn: a number field gives a number once when Enter is followed by
// leaving the field (a view's value comes back later, by a round trip), and again only once the
// person types; a tag field at its limit keeps its field usable and focused (Backspace still takes
// the last tag back) rather than disabling it under the focus.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { NumberField } from "../src/ui/lib/NumberField";
import { TagInput } from "../src/ui/lib/TagInput";

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function mount(draw: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => draw() as Element, host);
  return host;
}

function inputOf(host: HTMLElement): HTMLInputElement {
  const input = host.querySelector("input");
  if (!input) throw new Error("no input");
  return input;
}
const type = (input: HTMLInputElement, text: string) => {
  input.value = text;
  input.dispatchEvent(new InputEvent("input", { bubbles: true }));
};
const key = (input: HTMLInputElement, k: string) => {
  input.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }));
};
/** Leaving the field: the native `change` (the text changed), then `blur`, as a browser fires them. */
const leave = (input: HTMLInputElement) => {
  input.dispatchEvent(new Event("change", { bubbles: true }));
  input.dispatchEvent(new FocusEvent("blur"));
};

describe("a number field", () => {
  // The value stays 5: a plugin view's comes back later, so the field cannot tell by it.
  const draw = (onChange: (n: number | null) => void) => mount(() => createComponent(NumberField, { label: "Port", value: 5, onChange }));

  it("gives a typed number once, for Enter then leaving the field", () => {
    const onChange = vi.fn<(n: number | null) => void>();
    const input = inputOf(draw(onChange));
    type(input, "7");
    key(input, "Enter");
    leave(input);
    expect(onChange.mock.calls).toEqual([[7]]);
  });

  it("gives a step once when the field is left after it", () => {
    const onChange = vi.fn<(n: number | null) => void>();
    const input = inputOf(draw(onChange));
    key(input, "ArrowUp");
    leave(input);
    expect(onChange.mock.calls).toEqual([[6]]);
  });

  it("gives a number again once the person types again", () => {
    const onChange = vi.fn<(n: number | null) => void>();
    const input = inputOf(draw(onChange));
    type(input, "7");
    leave(input);
    type(input, "8");
    leave(input);
    expect(onChange.mock.calls).toEqual([[7], [8]]);
  });
});

describe("a tag field with a length limit", () => {
  it("cuts what is typed at that many characters, an emoji counting one", () => {
    const [tags, setTags] = createSignal<string[]>([]);
    const host = mount(() => createComponent(TagInput, { label: "Tags", maxTags: 5, maxLength: 3, get value() { return tags(); }, onChange: setTags }));
    const input = inputOf(host);
    type(input, "😀😀😀😀");
    expect(input.value).toBe("😀😀😀");
    key(input, "Enter");
    expect(tags()).toEqual(["😀😀😀"]);
  });
});

describe("a tag field at its limit", () => {
  it("keeps its field enabled and focused, read-only, and Backspace takes the last tag back", () => {
    const [tags, setTags] = createSignal<string[]>(["a"]);
    const host = mount(() => createComponent(TagInput, { label: "Tags", maxTags: 2, get value() { return tags(); }, onChange: setTags }));
    const input = inputOf(host);
    input.focus();
    type(input, "b");
    key(input, "Enter");
    expect(tags()).toEqual(["a", "b"]);
    expect(input.disabled).toBe(false);
    expect(input.readOnly).toBe(true);
    expect(document.activeElement).toBe(input);
    key(input, "Backspace");
    expect(tags()).toEqual(["a"]);
    expect(input.readOnly).toBe(false);
  });
});

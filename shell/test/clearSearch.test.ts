// @vitest-environment jsdom
// A filter field's clear button (ui/lib/fields.tsx `search`, `onClear`): drawn only with a value,
// it empties the field, tells the caller and puts focus back; the view's field (RemoteTextField)
// sends `input` with "" to its view.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { ElementNode } from "../src/plugins/tree";
import { CLEAR_BUTTON, ClearSearchButton, TextField } from "../src/ui/lib/fields";
import { lib } from "../src/ui/lib/libStrings";
import { TextField as RemoteTextField } from "../src/ui/plugins/RemoteTextField";
import type { Ctx } from "../src/ui/plugins/remoteCtx";

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function mount(draw: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => draw() as Element, host);
  return host;
}
const clearButton = (host: HTMLElement) => host.querySelector<HTMLButtonElement>(`button[aria-label="${lib("field.clearSearch")}"]`);
const inputOf = (host: HTMLElement): HTMLInputElement => {
  const input = host.querySelector("input");
  if (!input) throw new Error("no input");
  return input;
};

describe("a search field's clear button", () => {
  it("is drawn with a search field that has a value, and only then", () => {
    expect(clearButton(mount(() => createComponent(TextField, { label: "F", search: true, value: "ma" })))).not.toBeNull();
    for (const props of [{ search: true, value: "" }, { search: true }, { value: "ma" }, { search: true, value: "ma", disabled: true }]) {
      document.body.innerHTML = "";
      expect(clearButton(mount(() => createComponent(TextField, { label: "F", ...props }))), JSON.stringify(props)).toBeNull();
    }
  });

  it("stays out of the tab order", () => {
    expect(clearButton(mount(() => createComponent(TextField, { label: "F", search: true, value: "ma" })))?.tabIndex).toBe(-1);
  });

  it("empties the field, fires onInput with \"\" and focuses the input", () => {
    const seen: string[] = [];
    const host = mount(() => {
      const [value, setValue] = createSignal("ma");
      return createComponent(TextField, { label: "F", search: true, get value() { return value(); }, onInput: (v: string) => { seen.push(v); setValue(v); } });
    });
    clearButton(host)?.click();
    expect(seen).toEqual([""]);
    expect(inputOf(host).value).toBe("");
    expect(document.activeElement).toBe(inputOf(host));
    expect(clearButton(host)).toBeNull();
  });

  it("calls onClear instead when the caller gives one, and still focuses the input", () => {
    const onClear = vi.fn();
    const onInput = vi.fn();
    const host = mount(() => createComponent(TextField, { label: "F", search: true, value: "ma", onClear, onInput }));
    clearButton(host)?.click();
    expect(onClear).toHaveBeenCalledTimes(1);
    expect(onInput).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(inputOf(host));
  });
});

describe("ClearSearchButton and the native clear", () => {
  it("is a button named Clear search that calls its handler", () => {
    const onClear = vi.fn();
    const host = mount(() => createComponent(ClearSearchButton, { onClear }));
    clearButton(host)?.click();
    expect(onClear).toHaveBeenCalledTimes(1);
    expect(host.querySelector("button")?.className).toBe(CLEAR_BUTTON);
  });

  it("hides the browser's own clear in every field, so there is never a second x", () => {
    for (const props of [{ type: "search" as const }, { type: "search" as const, search: true }]) {
      document.body.innerHTML = "";
      expect(inputOf(mount(() => createComponent(TextField, { label: "F", ...props }))).className).toContain("[&::-webkit-search-cancel-button]:appearance-none");
    }
  });
});

describe("a view's search field", () => {
  const field = (value: string): ElementNode => ({ id: "f", kind: "element", tag: "ui-text-field", props: { label: "Search", search: true, value }, events: ["input"], children: [] });
  const ctx = (input: (id: string, value: string) => void): Ctx => ({
    rt: { input, event: vi.fn(), pick: vi.fn(), suggestions: { of: () => [], clear: vi.fn() }, tree: { listens: () => false, nodes: {} } },
    headingOffset: 0,
    root: () => undefined,
    el: () => undefined,
    setEl: () => undefined,
    domId: "view-t",
    workspace: "w",
    plugin: "p",
    view: "",
  } as unknown as Ctx);

  it("sends input \"\" to its view when the clear button is pressed", () => {
    const input = vi.fn();
    const host = mount(() => createComponent(RemoteTextField, { node: field("ma"), ctx: ctx(input) }));
    clearButton(host)?.click();
    expect(input).toHaveBeenCalledWith("f", "");
    expect(input).toHaveBeenCalledTimes(1);
  });

  it("draws no button while the field is empty", () => {
    expect(clearButton(mount(() => createComponent(RemoteTextField, { node: field(""), ctx: ctx(vi.fn()) })))).toBeNull();
  });
});

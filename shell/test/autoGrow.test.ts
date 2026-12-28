// @vitest-environment jsdom
// A text area that grows with its text (ui/lib/autoGrow.ts, TextArea's `grow`): from its rows to a
// share of the window, measured on a hidden copy; the person's drag wins; off, the page sizes it.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { TextArea } from "../src/ui/lib/fields";

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* no resize here */ } disconnect(): void { /* nothing held */ } });
  // 20 px a line: a copy's content is its lines' height; every box is laid out 300 px wide.
  Object.defineProperty(HTMLTextAreaElement.prototype, "scrollHeight", { configurable: true, get(this: HTMLTextAreaElement) { return this.value.split("\n").length * 20; } });
  Object.defineProperty(HTMLElement.prototype, "offsetWidth", { configurable: true, get: () => 300 });
  vi.stubGlobal("innerHeight", 400);
});

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const tick = () => new Promise<void>((resolve) => { queueMicrotask(resolve); });

describe("a text area that grows", () => {
  it("grows with its text up to its share of the window, shrinks back, keeps a dragged height, and lets go when off", async () => {
    const [text, setText] = createSignal("one");
    const [grow, setGrow] = createSignal<number | undefined>(0.5);
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(TextArea, { rows: 2, get grow() { return grow(); }, get value() { return text(); }, id: "box", style: { "line-height": "20px" } }), host);
    const box = host.querySelector<HTMLTextAreaElement>("#box");
    if (!box) throw new Error("no box");
    const heightFor = async (value: string) => { setText(value); await tick(); return box.style.height; };
    expect(await heightFor("one")).toBe("40px");
    expect(await heightFor("1\n2\n3\n4\n5")).toBe("100px");
    expect(await heightFor(Array.from({ length: 30 }, (_, i) => String(i)).join("\n"))).toBe("200px");
    expect(await heightFor("")).toBe("40px");
    // Typed by the person; then a height they dragged stays.
    box.value = "1\n2\n3";
    box.dispatchEvent(new InputEvent("input", { bubbles: true }));
    expect(box.style.height).toBe("60px");
    box.style.height = "150px";
    box.value = "1";
    box.dispatchEvent(new InputEvent("input", { bubbles: true }));
    expect(box.style.height).toBe("150px");
    setGrow(undefined);
    await tick();
    expect(box.style.height).toBe("");
  });
});

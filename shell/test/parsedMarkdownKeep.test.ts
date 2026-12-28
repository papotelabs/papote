// @vitest-environment jsdom
// A streamed reply keeps the DOM of the paragraphs that did not change between two parses.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { clearParsedMarkdownCache } from "../src/state/parsedMarkdown";
import { MessageMarkdown } from "../src/ui/dock/MessageMarkdown";

const paragraphs = (n: number, tail = "") => Array.from({ length: n }, (_, i) => `Paragraph number ${i}.`).join("\n\n") + tail;

describe("MessageMarkdown, re-parsed while it streams", () => {
  let host: HTMLElement;
  let dispose: () => void;
  beforeEach(() => {
    vi.useFakeTimers();
    clearParsedMarkdownCache();
    host = document.createElement("div");
    document.body.append(host);
  });
  afterEach(() => {
    dispose();
    host.remove();
    vi.useRealTimers();
  });

  it("keeps the paragraphs that did not change, and draws the new text", () => {
    const [text, setText] = createSignal(paragraphs(5));
    dispose = render(() => createComponent(MessageMarkdown, { get text() { return text(); }, streaming: true }), host);
    const before = [...host.querySelectorAll("p")];
    expect(before).toHaveLength(5);
    setText(paragraphs(5, " And more"));
    vi.advanceTimersByTime(100);
    const after = [...host.querySelectorAll("p")];
    expect(after).toHaveLength(5);
    for (let i = 0; i < 4; i++) expect(after[i]).toBe(before[i]);
    expect(after[4]?.textContent).toBe("Paragraph number 4. And more");
  });

  it("keeps the first paragraph when a new one is added", () => {
    const [text, setText] = createSignal(paragraphs(3));
    dispose = render(() => createComponent(MessageMarkdown, { get text() { return text(); }, streaming: true }), host);
    const first = host.querySelector("p");
    setText(`${paragraphs(3)}\n\nA fourth.`);
    vi.advanceTimersByTime(100);
    expect(host.querySelectorAll("p")).toHaveLength(4);
    expect(host.querySelector("p")).toBe(first);
  });

  it("keeps showing the text once the stream settles", () => {
    const [streaming, setStreaming] = createSignal(true);
    dispose = render(() => createComponent(MessageMarkdown, { text: paragraphs(3), get streaming() { return streaming(); } }), host);
    setStreaming(false);
    // The settled draw differs from the streaming one, so nodes may be rebuilt: only the text is asserted.
    expect([...host.querySelectorAll("p")].map((p) => p.textContent)).toEqual(["Paragraph number 0.", "Paragraph number 1.", "Paragraph number 2."]);
  });
});

// @vitest-environment jsdom
// The agent chip's panel: its agents' filter (ui/dock/AgentList.tsx) and its place beside the chip
// (Popover's `fit`, overlay.ts and placement.ts's placeBeside).

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AgentList } from "../src/ui/dock/AgentList";
import { Popover } from "../src/ui/lib";

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const agent = (value: string, label: string) => ({ value, label });
const NINE = [
  agent("assistant", "Assistant"), agent("rust-writer", "Rust writer"), agent("resume", "Résumé maker"),
  ...["a", "b", "c", "d", "e", "f"].map((x) => agent(`helper-${x}`, `Helper ${x.toUpperCase()}`)),
];

describe("the agents' filter", () => {
  it("matches label and id whatever the case and accents, keeps the chosen agent, says none, and empties on Escape", () => {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(AgentList, { labelledBy: "x", value: "assistant", options: NINE, disabled: false, lead: () => null, onChange: () => undefined }), host);
    const field = host.querySelector<HTMLInputElement>("[data-pp-filter]");
    if (!field) throw new Error("no filter");
    const listed = () => Array.from(host.querySelectorAll("[role=option]"), (o) => o.getAttribute("data-value"));
    const type = (text: string) => { field.value = text; field.dispatchEvent(new InputEvent("input", { bubbles: true })); };
    type("RESUME");
    expect(listed()).toEqual(["assistant", "resume"]);
    type("st-wr");
    expect(listed()).toEqual(["assistant", "rust-writer"]);
    type("nobody");
    expect(listed()).toEqual(["assistant"]);
    expect(host.querySelector("[data-pp=no-agent]")?.textContent).toBe("No agent matches");
    // Filled, the field owns Escape (overlay.ts): it empties; empty, the panel's Escape closes it.
    const escape = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    field.dispatchEvent(escape);
    expect([escape.defaultPrevented, field.value, field.getAttribute("data-own-escape")]).toEqual([true, "", "false"]);
    expect(listed()).toHaveLength(9);
  });
});

describe("the panel beside its chip", () => {
  it("is capped to the room under the chip and the top bar, and scrolls inside", async () => {
    vi.stubGlobal("innerHeight", 600);
    vi.stubGlobal("ResizeObserver", class { observe(): void { /* measured once */ } disconnect(): void { /* nothing held */ } });
    Object.defineProperty(HTMLElement.prototype, "scrollHeight", { configurable: true, get: () => 900 });
    const chip = document.createElement("button");
    chip.getBoundingClientRect = () => DOMRect.fromRect({ x: 20, y: 60, width: 100, height: 20 });
    document.body.append(chip);
    const [open, setOpen] = createSignal(true);
    dispose = render(() => createComponent(Popover, { get open() { return open(); }, anchor: chip, label: "Agent", fit: true, onClose: () => { setOpen(false); }, children: "Body" }), document.body);
    const panel = () => document.querySelector<HTMLElement>("[data-overlay=popover]");
    // Under the chip: 600 less the edge, less the chip's bottom and the gap.
    await vi.waitFor(() => { expect(panel()?.style.maxHeight).toBe("508px"); });
    expect(panel()?.style.top).toBe("84px");
    vi.unstubAllGlobals();
  });
});

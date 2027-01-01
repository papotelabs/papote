// @vitest-environment jsdom
// `ui-conflict` keeps a keyboard user's place (ui/lib/git/Conflict.tsx). QA: pressing Enter on
// "Use ours" swapped the button for Undo and the focus fell to the page's body, the next Tab
// starting from the top. The focus now goes to Undo, back to Use ours after Undo, and a focus that
// was elsewhere stays where it was.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import { Conflict } from "../src/ui/lib/git/Conflict";

const TEXT = ["a", "<<<<<<< ours", "one", "=======", "uno", ">>>>>>> theirs", "b", "<<<<<<< ours", "two", "=======", "dos", ">>>>>>> theirs", "c"].join("\n");

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function mount(): HTMLElement {
  const host = document.createElement("div");
  const elsewhere = document.createElement("input");
  elsewhere.id = "elsewhere";
  document.body.append(elsewhere, host);
  dispose = render(() => createComponent(Conflict, { label: "Conflicts", text: TEXT }), host);
  return host;
}
const action = (host: HTMLElement, block: number, name: string) => host.querySelector<HTMLElement>(`[data-conflict="${String(block)}"] [data-conflict-action="${name}"]`);

describe("a conflict's choices from the keyboard", () => {
  it("move the focus to Undo, and back to Use ours after Undo", () => {
    const host = mount();
    const ours = action(host, 0, "ours");
    ours?.focus();
    ours?.click();
    expect(document.activeElement).toBe(action(host, 0, "undo"));
    action(host, 0, "undo")?.click();
    expect(document.activeElement).toBe(action(host, 0, "ours"));
  });

  it("move it from Use theirs and Use both too", () => {
    const host = mount();
    const both = action(host, 1, "both");
    both?.focus();
    both?.click();
    expect(document.activeElement).toBe(action(host, 1, "undo"));
  });

  it("move it to the next unresolved block's first choice when the block is gone (its file taken as the text)", () => {
    const host = document.createElement("div");
    document.body.append(host);
    const [text, setText] = createSignal(TEXT);
    dispose = render(() => createComponent(Conflict, { label: "Conflicts", get text() { return text(); }, onChange: (c) => { setText(c.text); } }), host);
    const ours = action(host, 0, "ours");
    ours?.focus();
    ours?.click();
    // The first conflict is now plain text: the one left is numbered 0.
    expect(host.querySelectorAll("[data-conflict]")).toHaveLength(1);
    expect(document.activeElement).toBe(action(host, 0, "ours"));
  });

  it("move it to the block after, not the first, when a middle one of three is taken as the text", () => {
    const three = [TEXT, "<<<<<<< ours", "three", "=======", "tres", ">>>>>>> theirs", "d"].join("\n");
    const host = document.createElement("div");
    document.body.append(host);
    const [text, setText] = createSignal(three);
    dispose = render(() => createComponent(Conflict, { label: "Conflicts", get text() { return text(); }, onChange: (c) => { setText(c.text); } }), host);
    const theirs = action(host, 1, "theirs");
    theirs?.focus();
    theirs?.click();
    expect(host.querySelectorAll("[data-conflict]")).toHaveLength(2);
    // The third conflict, now numbered 1, not the first.
    expect(document.activeElement).toBe(action(host, 1, "ours"));
    expect(document.activeElement?.closest("[data-conflict]")?.textContent).toContain("three");
  });

  it("never move a focus that was elsewhere", () => {
    const host = mount();
    const elsewhere = document.getElementById("elsewhere");
    elsewhere?.focus();
    action(host, 0, "theirs")?.click();
    expect(document.activeElement).toBe(elsewhere);
  });
});

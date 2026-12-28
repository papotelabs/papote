// @vitest-environment jsdom
// Home's prompt (ui/HomePrompt.tsx): Enter asks, once; Shift+Enter and a composition do not.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

const fakes = vi.hoisted(() => ({ start: vi.fn<() => Promise<string>>(), navigate: vi.fn() }));
vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  startConversation: fakes.start,
}));
vi.mock("../src/state/router", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/router")>()),
  navigate: fakes.navigate,
}));
vi.mock("../src/state/startChoice", () => ({ createStartChoice: () => ({ value: () => null, patch: () => ({}), choose: () => undefined }) }));
vi.mock("../src/ui/plugins/WandButton", () => ({ WandButton: () => null }));

const { HomePrompt } = await import("../src/ui/HomePrompt");

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

describe("Home's prompt", () => {
  it("asks on Enter, once, and leaves Shift+Enter and a composition to the box", async () => {
    fakes.start.mockResolvedValue("c_new");
    dispose = render(() => createComponent(HomePrompt, {}), document.body);
    const box = document.querySelector<HTMLTextAreaElement>("#home-prompt-text");
    if (!box) throw new Error("no box");
    box.value = "Hello";
    box.dispatchEvent(new InputEvent("input", { bubbles: true }));
    const press = (init: KeyboardEventInit) => !box.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true, ...init }));
    expect([press({ shiftKey: true }), press({ isComposing: true })]).toEqual([false, false]);
    expect(fakes.start).not.toHaveBeenCalled();
    expect([press({}), press({ ctrlKey: true })]).toEqual([true, true]);
    await vi.waitFor(() => { expect(fakes.navigate).toHaveBeenCalledOnce(); });
    expect(fakes.start).toHaveBeenCalledOnce();
    expect(document.querySelector('[data-action="ask"]')?.textContent).toBe("Ask ↵");
  });
});

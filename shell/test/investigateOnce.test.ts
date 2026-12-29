// @vitest-environment jsdom
// Investigate starts one conversation per error at a time (state/investigate.ts): a second press
// while the first is still starting, from the same button, from a button drawn anew (a popover
// closed and opened again) or from the bar's failure menu, starts nothing more; once the start
// settles, a press starts again, so a failure can be retried; another error is apart. The bar's
// menu item is greyed, saying it is starting, meanwhile (ui/plugins/BarViewFailed.tsx).

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const startConversation = vi.hoisted(() => vi.fn<(workspace: string | null, text: string) => Promise<string>>());
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), startConversation }));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: () => undefined, framedWorkspace: () => "dev" }));

import { investigate } from "../src/state/investigate";
import { InvestigateError } from "../src/ui/InvestigateButton";
import { ViewFailed } from "../src/ui/plugins/ViewFailed";

/** A start that answers when the test says. */
function held(): { answer: (id: string) => void; fail: (why: string) => void } {
  const hooks: { answer: (id: string) => void; fail: (why: string) => void } = { answer: () => undefined, fail: () => undefined };
  startConversation.mockImplementationOnce(() => new Promise<string>((resolve, reject) => {
    hooks.answer = resolve;
    hooks.fail = (why) => { reject(new Error(why)); };
  }));
  return { answer: (id) => { hooks.answer(id); }, fail: (why) => { hooks.fail(why); } };
}

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  startConversation.mockReset();
});

function mount(draw: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw as () => Element, host);
  return host;
}

describe("investigate", () => {
  it("answers the start under way for the same error, shown at another time, and starts again once it settled", async () => {
    startConversation.mockResolvedValue("c_other");
    const start = held();
    const first = investigate({ surface: "toast", message: "Boom", at: 1 });
    const again = investigate({ surface: "toast", message: "Boom", at: 2 });
    const other = investigate({ surface: "toast", message: "Bang", at: 1 });
    await vi.waitFor(() => { expect(startConversation).toHaveBeenCalledTimes(2); });
    start.answer("c_1");
    await expect(first).resolves.toBe("c_1");
    await expect(again).resolves.toBe("c_1");
    await expect(other).resolves.toBe("c_other");
    startConversation.mockResolvedValue("c_2");
    await expect(investigate({ surface: "toast", message: "Boom", at: 3 })).resolves.toBe("c_2");
    expect(startConversation).toHaveBeenCalledTimes(3);
  });

  it("lets a failed start be tried again", async () => {
    const start = held();
    const first = investigate({ surface: "toast", message: "Boom", at: 0 });
    await vi.waitFor(() => { expect(startConversation).toHaveBeenCalledTimes(1); });
    start.fail("no backend");
    await expect(first).rejects.toThrow("no backend");
    startConversation.mockResolvedValue("c_1");
    await expect(investigate({ surface: "toast", message: "Boom", at: 0 })).resolves.toBe("c_1");
    expect(startConversation).toHaveBeenCalledTimes(2);
  });
});

describe("Investigate drawn anew while it starts", () => {
  it("starts one conversation from a button closed and opened again", async () => {
    const start = held();
    const draw = () => mount(() => createComponent(InvestigateError, { surface: "bell", area: "Bell list", message: "The list could not be read." }));
    draw().querySelector<HTMLButtonElement>('[data-action="investigate"]')?.click();
    await vi.waitFor(() => { expect(startConversation).toHaveBeenCalledTimes(1); });
    // The popover closes and opens again: a new button, its own guard lost.
    dispose?.();
    draw().querySelector<HTMLButtonElement>('[data-action="investigate"]')?.click();
    start.answer("c_1");
    await Promise.resolve();
    expect(startConversation).toHaveBeenCalledTimes(1);
  });
});

describe("the bar's failure menu", () => {
  it("greys Investigate, saying it is starting, until the start settles", async () => {
    const start = held();
    const host = mount(() => createComponent(ViewFailed, { pluginName: "git", plugin: "git", path: "chip.js", view: "shell.status", reason: "boom", compact: true, inBar: true, onReload: () => undefined }));
    const menu = () => host.querySelector<HTMLButtonElement>('[data-action="view-failed-menu"]');
    const item = () => document.querySelector<HTMLButtonElement>('[data-menu="view-failed"] [data-action="investigate"]');
    menu()?.click();
    item()?.click();
    menu()?.click();
    await vi.waitFor(() => { expect(item()?.textContent).toContain("Starting…"); });
    expect(item()?.disabled || item()?.getAttribute("aria-disabled") === "true").toBe(true);
    item()?.click();
    start.fail("the server is gone");
    await vi.waitFor(() => { expect(item()?.textContent).toContain("Investigate"); });
    expect(startConversation).toHaveBeenCalledTimes(1);
    expect(menu()?.title).toContain("the server is gone");
    // Free again: a second press starts again.
    startConversation.mockResolvedValue("c_1");
    if (!item()) menu()?.click();
    item()?.click();
    await vi.waitFor(() => { expect(startConversation).toHaveBeenCalledTimes(2); });
  });
});

// @vitest-environment jsdom
// The Papote card's Check now (ui/settings/CheckNowButton.tsx): it asks first, plugin updates on
// or off, Papote and plugins first among the answers; Cancel and Escape check nothing.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const fake = vi.hoisted(() => ({ run: vi.fn<(scope: string) => Promise<void>>(() => Promise.resolve()) }));
vi.mock("../src/state/checkNowRun", () => ({ checkNow: { running: () => false, run: fake.run } }));

const { takeFlags } = await import("../src/state/experimental");
const { CheckNowButton } = await import("../src/ui/settings/CheckNowButton");

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  // jsdom's <dialog> may lack the modal calls: a plain open is enough here.
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  fake.run.mockClear();
});

const flush = () => new Promise((r) => setTimeout(r, 0));
const press = (action: string) => { document.querySelector<HTMLButtonElement>(`[data-action="${action}"]`)?.click(); };
const dialog = () => document.querySelector<HTMLDialogElement>('[data-dialog="update-check-scope"]');

function draw() {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(CheckNowButton, {}), host);
}

describe("Check now", () => {
  it("asks first with plugin updates on, Cancel first and the recommended answer last, as every footer; Cancel and Escape check nothing", async () => {
    takeFlags({ remoteMarketplace: true, updates: true });
    draw();
    expect(dialog()?.open).toBe(false);
    press("update-check");
    await flush();
    expect(dialog()?.open).toBe(true);
    const answers = [...(dialog()?.querySelectorAll<HTMLButtonElement>(".ui-dialog-body button") ?? [])].map((b) => b.dataset.action);
    expect(answers).toEqual(["update-check-cancel", "update-check-papote", "update-check-all"]);
    // The first focus is the safe answer, not the ✕.
    expect((document.activeElement as HTMLElement | null)?.dataset.action).toBe("update-check-cancel");
    expect(fake.run).not.toHaveBeenCalled();

    press("update-check-cancel");
    await flush();
    expect(dialog()?.open).toBe(false);

    press("update-check");
    await flush();
    dialog()?.dispatchEvent(new Event("cancel", { cancelable: true }));
    await flush();
    expect(dialog()?.open).toBe(false);
    expect(fake.run).not.toHaveBeenCalled();
  });

  it("runs the scope chosen, and closes the question", async () => {
    takeFlags({ remoteMarketplace: true, updates: true });
    draw();
    press("update-check");
    await flush();
    press("update-check-all");
    await flush();
    expect(dialog()?.open).toBe(false);
    expect(fake.run).toHaveBeenLastCalledWith("papote-and-plugins");

    press("update-check");
    await flush();
    press("update-check-papote");
    expect(fake.run).toHaveBeenLastCalledWith("papote");
    expect(fake.run).toHaveBeenCalledTimes(2);
  });

  it("asks all the same with plugin updates off, and runs the scope chosen", async () => {
    takeFlags({ remoteMarketplace: false, updates: true });
    draw();
    press("update-check");
    await flush();
    expect(dialog()?.open).toBe(true);
    expect(fake.run).not.toHaveBeenCalled();
    // The plugins' check is refused then, and falls back to Papote's alone (checkNow.test.ts).
    press("update-check-all");
    await flush();
    expect(dialog()?.open).toBe(false);
    expect(fake.run).toHaveBeenCalledWith("papote-and-plugins");
  });
});

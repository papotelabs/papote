// @vitest-environment jsdom
// "Install from folder or zip…" in the desktop app: the system dialog (a path on this computer)
// only when the server reads this computer's disk; with a remote server the button opens Papote's
// own file dialog, which browses the server's machine.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { getLaunch, takeLaunchSeam } from "../src/api/launch";
import { InstallPicker } from "../src/ui/settings/InstallPicker";

const TOKEN = ["01234567", "89abcdef"].join("").repeat(2);

// jsdom has no modal dialogs: this stands in for the one the file dialog opens.
if (typeof HTMLDialogElement.prototype.showModal !== "function") {
  HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
}
if (typeof HTMLDialogElement.prototype.close !== "function") {
  HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
}

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.replaceChildren();
  Reflect.deleteProperty(globalThis, "isTauri");
  vi.unstubAllGlobals();
});

async function launchedOn(url: string): Promise<void> {
  Object.defineProperty(window, "__PAPOTE_LAUNCH__", { value: () => Promise.resolve({ url, token: TOKEN }), configurable: true });
  takeLaunchSeam();
  await getLaunch();
}

function button(): HTMLButtonElement | null {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(InstallPicker, { workspace: "dev" }), host);
  return host.querySelector<HTMLButtonElement>("[data-action=install-from-file]");
}

describe("InstallPicker with the app", () => {
  it("uses the system dialog's menu when the server is on this computer", async () => {
    Object.defineProperty(globalThis, "isTauri", { value: true, configurable: true });
    await launchedOn("ws://127.0.0.1:7420");
    expect(button()?.getAttribute("aria-haspopup")).toBe("menu");
  });

  it("uses the server's file dialog when the server is remote", async () => {
    Object.defineProperty(globalThis, "isTauri", { value: true, configurable: true });
    await launchedOn("wss://papote.example.com");
    const b = button();
    expect(b?.getAttribute("aria-haspopup")).toBe("dialog");
    b?.click();
    await vi.waitFor(() => { expect(document.querySelector("[data-node=install-from-file]")).not.toBeNull(); });
    expect(document.querySelector("[data-action=install-pick-folder]")).toBeNull();
  });
});

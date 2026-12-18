// @vitest-environment jsdom
// The file dialog's list, when a folder cannot be read: its reason, with Investigate beside it.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const startConversation = vi.hoisted(() => vi.fn<(workspace: string | null, text: string) => Promise<string>>(() => Promise.resolve("c_new")));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), startConversation }));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: () => undefined, framedWorkspace: () => "dev" }));

import { BrowseError, type FileBrowser } from "../src/ui/lib/fileBrowse";
import { FileDialog } from "../src/ui/lib/FileDialog";

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; startConversation.mockClear(); });

const flush = () => new Promise((r) => setTimeout(r, 0));
const unreadable: FileBrowser = {
  scoped: false,
  list: () => Promise.reject(new BrowseError("unreadable", "Access is denied (os error 5)")),
  stat: () => Promise.reject(new BrowseError(null, "no stat")),
};

describe("the file dialog's list", () => {
  it("says why the folder could not be read, and investigates it", async () => {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(FileDialog, {
      open: true, mode: "folder", browser: unreadable, onChoose: () => undefined, onClose: () => undefined,
    }), host);
    await flush();
    await flush();
    expect(document.body.querySelector('[data-part="file-dialog-error"]')?.textContent).toBe("Access is denied (os error 5)");
    document.body.querySelector<HTMLButtonElement>('[data-action="investigate"]')?.click();
    await flush();
    const text = startConversation.mock.calls[0]?.[1] ?? "";
    expect(text).toContain("Access is denied (os error 5)");
    expect(text).toContain("- Page or section: File dialog");
  });
});

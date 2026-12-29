// @vitest-environment jsdom
// The file dialog's keyboard (ui/lib/FileDialog.tsx): the list of a folder opened from the list, by
// Up or by a crumb takes the focus, so the arrows keep working (it was lost with the list that was
// unmounted while the folder was read); a folder that draws no list gives it to Up; the path field
// and the hidden files switch keep it. And the path field says what it takes.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { FsListResult } from "@bindings/FsListResult";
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
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

/** A small machine: `gone` is listed in `C:\` but cannot be read. */
const FOLDERS = new Map<string, { parent: string | null; names: string[] }>([
  ["", { parent: null, names: ["C:\\"] }],
  ["C:\\", { parent: "", names: ["empty", "gone", "src"] }],
  ["C:\\empty", { parent: "C:\\", names: [] }],
  ["C:\\src", { parent: "C:\\", names: ["lib"] }],
  ["C:\\src\\lib", { parent: "C:\\src", names: [] }],
]);
const list = vi.fn<FileBrowser["list"]>((path) => {
  const folder = FOLDERS.get(path);
  if (!folder) return Promise.reject(new BrowseError("not-found", "gone"));
  const result: FsListResult = { path, parent: folder.parent, entries: folder.names.map((name) => ({ name, kind: "folder" })), more: 0, access: "write" };
  return Promise.resolve(result);
});
const browser: FileBrowser = { scoped: false, list, stat: () => Promise.reject(new BrowseError(null, "no stat")) };

const one = (selector: string): HTMLElement => {
  const el = document.body.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`no ${selector}`);
  return el;
};
const rows = () => one("[role=listbox]");
const pathField = (): HTMLInputElement => {
  const el = one('[data-part="file-dialog-path"]');
  if (!(el instanceof HTMLInputElement)) throw new Error("the path field is not an input");
  return el;
};
const upButton = () => one('[data-action="file-dialog-up"]');
const key = (el: Element, k: string, more: KeyboardEventInit = {}) => {
  el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, ...more }));
};
/** The folder shown is `path` and its list holds the keyboard. */
const listFocusedAt = (path: string) => vi.waitFor(() => {
  expect(pathField().value).toBe(path);
  expect(document.activeElement).toBe(rows());
});

/** The dialog open at `value`, its first list focused. */
async function openAt(value: string): Promise<void> {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(FileDialog, { open: true, mode: "folder", browser, value, onChoose: () => undefined, onClose: () => undefined }), host);
  await listFocusedAt(value);
}

describe("the file dialog's keyboard", () => {
  it("stays in the list of a folder opened with Enter, so the arrows and Enter go on", async () => {
    await openAt("");
    key(rows(), "Enter");
    await listFocusedAt("C:\\");
    // empty, gone, src: two rows down is src.
    key(rows(), "ArrowDown");
    key(rows(), "ArrowDown");
    key(rows(), "Enter");
    await listFocusedAt("C:\\src");
  });

  it("goes back to the list after Backspace, Alt+ArrowUp, the Up button and a crumb", async () => {
    await openAt("C:\\src");
    key(rows(), "Backspace");
    await listFocusedAt("C:\\");
    key(rows(), "ArrowUp", { altKey: true });
    await listFocusedAt("");
    key(rows(), "Enter");
    await listFocusedAt("C:\\");
    upButton().focus();
    upButton().click();
    await listFocusedAt("");
    key(rows(), "Enter");
    await listFocusedAt("C:\\");
    const top = one('[data-crumb=""]');
    top.focus();
    top.click();
    await listFocusedAt("");
  });

  it("goes to Up in a folder that draws no list: an empty one, one that cannot be read", async () => {
    await openAt("C:\\");
    key(rows(), "Enter");
    await vi.waitFor(() => {
      expect(pathField().value).toBe("C:\\empty");
      expect(document.activeElement).toBe(upButton());
    });
    upButton().click();
    await listFocusedAt("C:\\");
    // Back from `empty`, which is highlighted: one row down is `gone`.
    key(rows(), "ArrowDown");
    key(rows(), "Enter");
    await vi.waitFor(() => {
      expect(document.body.querySelector('[data-part="file-dialog-error"]')?.textContent).toBe("There is no folder at this path.");
      expect(document.activeElement).toBe(upButton());
    });
  });

  it("leaves the focus in the path field after Enter there", async () => {
    await openAt("");
    const field = pathField();
    field.focus();
    field.value = "C:\\src";
    field.dispatchEvent(new InputEvent("input", { bubbles: true }));
    key(field, "Enter");
    await vi.waitFor(() => { expect(document.body.querySelector('[aria-current="location"]')?.textContent).toBe("src"); });
    expect(document.activeElement).toBe(field);
  });

  it("leaves the focus on the hidden files switch when it lists the folder again", async () => {
    await openAt("C:\\");
    const hidden = one('[data-action="file-dialog-hidden"]');
    hidden.focus();
    hidden.click();
    await vi.waitFor(() => {
      expect(list).toHaveBeenLastCalledWith("C:\\", { hidden: true });
      expect(rows().isConnected).toBe(true);
    });
    expect(document.activeElement).toBe(hidden);
    // The switch is the session's: back off for the other tests.
    hidden.click();
    await vi.waitFor(() => { expect(list).toHaveBeenLastCalledWith("C:\\", { hidden: false }); });
  });

  it("names its path field and says what it takes", async () => {
    await openAt("");
    expect(pathField().getAttribute("aria-label")).toBe("Path");
    expect(pathField().placeholder).toBe("Type or paste a path");
  });
});

// @vitest-environment jsdom
// The workspace dialogs' Cancel is off while their call runs: closing mid-call would lose a refusal
// the dialog then has nowhere to show (review S6).

import type { Workspace } from "@bindings/Workspace";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const calls = vi.hoisted(() => ({ release: () => { /* set per test */ } }));
vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  deleteWorkspace: () => new Promise<void>((resolve) => { calls.release = resolve; }),
}));

import { DeleteWorkspaceDialog } from "../src/ui/workspace/WorkspaceDialogs";

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  // jsdom's <dialog> may lack the modal calls: a plain open is enough here.
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

describe("Delete workspace", () => {
  it("disables Cancel while the delete runs", async () => {
    const onClose = vi.fn();
    const workspace = { slug: "dev", name: "Dev", folder: null } as unknown as Workspace;
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(DeleteWorkspaceDialog, { open: true, workspace, onClose, onDeleted: () => undefined }), host);
    const cancel = () => document.querySelector<HTMLButtonElement>('[data-action="cancel-delete"]');
    expect(cancel()?.disabled).toBe(false);
    document.querySelector<HTMLButtonElement>('[data-action="confirm-delete"]')?.click();
    // Cancel has the dialog's first focus, so it is held: off for a press, without losing the focus.
    expect(cancel()?.getAttribute("aria-disabled")).toBe("true");
    cancel()?.click();
    expect(onClose).not.toHaveBeenCalled();
    calls.release();
    await new Promise((r) => setTimeout(r, 0));
    expect(cancel()?.disabled).toBe(false);
  });
});

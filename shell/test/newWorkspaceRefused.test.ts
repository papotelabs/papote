// @vitest-environment jsdom
// The New workspace dialog's refusals (ui/workspace/NewWorkspaceDialog.tsx, state/workspaceMenu.ts,
// api/errorData.ts): a refusal whose -32602 `data.field` names the name or the folder is said under
// that field, which is marked invalid, described by it and focused, with no Investigate (it is the
// person's to fix); a refusal that names no field stays at the bottom, with Investigate.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { codes, RpcFailure } from "../src/api/rpc";

const createWorkspace = vi.hoisted(() => vi.fn<(name: string, folder: string | null) => Promise<unknown>>());
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), createWorkspace }));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: () => undefined }));

const { workspaceCreateField } = await import("../src/api/errorData");
const { NewWorkspaceDialog } = await import("../src/ui/workspace/NewWorkspaceDialog");

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
  HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; createWorkspace.mockReset(); });

const refusal = (data: unknown) => new RpcFailure({ code: codes.invalidParams, message: "Give the folder's full path.", data });

function input(host: HTMLElement, selector: string): HTMLInputElement {
  const el = host.querySelector(selector);
  if (!(el instanceof HTMLInputElement)) throw new Error(`no input at ${selector}`);
  return el;
}

/** The dialog with its name and folder filled, Create pressed. */
function submitted(folder: string): { host: HTMLElement; name: HTMLInputElement; path: HTMLInputElement } {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(NewWorkspaceDialog, { open: true, onClose: () => undefined }), host);
  const name = input(host, '[data-field="workspace-name"]');
  const path = input(host, 'input[name="folder"]');
  name.value = "Diet";
  name.dispatchEvent(new InputEvent("input", { bubbles: true }));
  path.value = folder;
  path.dispatchEvent(new InputEvent("input", { bubbles: true }));
  const create = host.querySelector<HTMLButtonElement>('[data-action="create-workspace"]');
  create?.focus();
  create?.click();
  return { host, name, path };
}

describe("a refusal of the New workspace dialog", () => {
  it("names the folder: said under the folder, which is invalid, described by its hint and the refusal, and focused", async () => {
    createWorkspace.mockRejectedValue(refusal({ field: "folder" }));
    const { host, name, path } = submitted("garden");
    await vi.waitFor(() => { expect(document.activeElement).toBe(path); });
    const said = host.querySelector('[role="alert"]');
    expect(said?.textContent).toBe("Give the folder's full path.");
    expect(path.getAttribute("aria-invalid")).toBe("true");
    const describedBy = (path.getAttribute("aria-describedby") ?? "").split(/\s+/);
    expect(describedBy).toContain(said?.id);
    expect(describedBy.some((id) => id.startsWith("ws-new-folder-hint-"))).toBe(true);
    expect(host.querySelector('[data-action="investigate"]')).toBeNull();
    expect(host.querySelector("[data-form-error]")).toBeNull();
    expect(name.hasAttribute("aria-invalid")).toBe(false);
  });

  it("names the name: said under the Name field, which is focused, with no Investigate", async () => {
    createWorkspace.mockRejectedValue(refusal({ field: "name" }));
    const { host, name, path } = submitted("C:\\garden");
    await vi.waitFor(() => { expect(name.getAttribute("aria-invalid")).toBe("true"); });
    expect(document.activeElement).toBe(name);
    expect(name.getAttribute("aria-describedby")).toBe(host.querySelector('[role="alert"]')?.id);
    expect(host.querySelector('[data-action="investigate"]')).toBeNull();
    expect(path.hasAttribute("aria-invalid")).toBe(false);
  });

  it("names no field: at the bottom, with Investigate", async () => {
    createWorkspace.mockRejectedValue(refusal(null));
    const { host, path } = submitted("C:\\garden");
    await vi.waitFor(() => { expect(host.querySelector('[data-action="investigate"]')).not.toBeNull(); });
    expect(host.querySelector("[data-form-error]")?.textContent).toContain("Give the folder's full path.");
    expect(path.hasAttribute("aria-invalid")).toBe(false);
  });
});

describe("workspaceCreateField", () => {
  it("reads the field of an invalid-params refusal, and nothing else", () => {
    expect(workspaceCreateField(refusal({ field: "folder" }))).toEqual({ field: "folder" });
    expect(workspaceCreateField(refusal({ field: "name" }))).toEqual({ field: "name" });
    expect(workspaceCreateField(refusal({ field: "colour" }))).toBeNull();
    expect(workspaceCreateField(refusal("folder"))).toBeNull();
    expect(workspaceCreateField(new RpcFailure({ code: codes.internal, message: "x", data: { field: "name" } }))).toBeNull();
    expect(workspaceCreateField(new Error("x"))).toBeNull();
  });
});

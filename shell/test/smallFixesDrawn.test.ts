// @vitest-environment jsdom
// Small fixes from a review of the running screens, drawn: a rename dialog selects the name it opens
// on, so typing replaces it; New workspace and the workspace's Rename… say a missing name without
// Investigate and put the focus in the Name field; the Remove plugin dialog confirms with a danger button; a failed
// plugin's reason wraps in its box; the log memory select is not held to a number field's width;
// the boot screen says Try again.

import type { Conversation } from "@bindings/Conversation";
import type { Workspace } from "@bindings/Workspace";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const createWorkspace = vi.hoisted(() => vi.fn<(name: string, folder: string | null) => Promise<unknown>>());
const renameWorkspace = vi.hoisted(() => vi.fn<(slug: string, name: string) => Promise<unknown>>());
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), createWorkspace, renameWorkspace }));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: () => undefined }));
// The Add dialog's plan never answers here: only its buttons are looked at.
vi.mock("../src/state/plugins", async (importOriginal) => ({ ...(await importOriginal<object>()), planAdd: () => new Promise(() => undefined) }));

import type { Boot } from "../src/state/bootController";
import { BootPanel } from "../src/ui/boot/BootPanel";
import { RenameConversationDialog } from "../src/ui/dock/RenameDialog";
import { PluginFailed } from "../src/ui/plugins/PluginTabPage";
import { LogSettings } from "../src/ui/settings/LogSettings";
import { PluginChangeDialog } from "../src/ui/settings/PluginChangeDialog";
import { NewWorkspaceDialog } from "../src/ui/workspace/NewWorkspaceDialog";
import { RenameWorkspaceDialog } from "../src/ui/workspace/WorkspaceDialogs";

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  // As a browser's modal dialog does: opening focuses its `autofocus` element at once; closing
  // takes the focus out of it and fires `close`.
  HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) {
    this.open = true;
    this.querySelector<HTMLElement>("[autofocus]")?.focus();
  };
  HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) {
    this.open = false;
    if (document.activeElement instanceof HTMLElement && this.contains(document.activeElement)) document.activeElement.blur();
    this.dispatchEvent(new Event("close"));
  };
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  createWorkspace.mockReset();
  renameWorkspace.mockReset();
});

function mount(draw: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw as () => Element, host);
  return host;
}
/** The one element matching `selector`, of the kind asked for. */
function need<T extends HTMLElement>(root: ParentNode, selector: string, kind: new () => T): T {
  const el = root.querySelector(selector);
  if (!(el instanceof kind)) throw new Error(`no ${kind.name} at ${selector}`);
  return el;
}
/** Waits until the dialog's field has the focus with all of `text` selected. */
async function selectedWhole(field: HTMLInputElement, text: string): Promise<void> {
  await vi.waitFor(() => {
    expect(document.activeElement).toBe(field);
    expect(field.value).toBe(text);
    expect([field.selectionStart, field.selectionEnd]).toEqual([0, text.length]);
  });
}

describe("a rename dialog", () => {
  // The dialog writes the name into the field as it opens, after the focus: the selection must hold.
  it("selects the conversation's whole title as it opens, each time, whatever was typed before", async () => {
    const [open, setOpen] = createSignal(false);
    const conversation = { id: "c_1", title: "Fix the build" } as Conversation;
    const host = mount(() => createComponent(RenameConversationDialog, { get open() { return open(); }, conversation, onClose: () => setOpen(false) }));
    const field = need(host, '[data-field="conversation-title"]', HTMLInputElement);
    setOpen(true);
    await selectedWhole(field, "Fix the build");
    // The field finds its dialog, whose closing arms the next opening, in its first frame.
    await new Promise((resolve) => { requestAnimationFrame(resolve); });
    field.value = "Fix the build, then stop";
    field.dispatchEvent(new InputEvent("input", { bubbles: true }));
    setOpen(false);
    await vi.waitFor(() => { expect(need(host, "dialog", HTMLDialogElement).open).toBe(false); });
    setOpen(true);
    await selectedWhole(field, "Fix the build");
  });

  it("selects the workspace's whole name as it opens", async () => {
    const [open, setOpen] = createSignal(false);
    const workspace = { slug: "test", name: "Test bench" } as Workspace;
    const host = mount(() => createComponent(RenameWorkspaceDialog, { get open() { return open(); }, workspace, onClose: () => setOpen(false) }));
    setOpen(true);
    await selectedWhole(need(host, '[data-field="workspace-name"]', HTMLInputElement), "Test bench");
  });
});

const alertText = (host: HTMLElement) => host.querySelector('[role="alert"]')?.textContent ?? null;

describe("the workspace's Rename… dialog", () => {
  const workspace = { slug: "test", name: "Test bench" } as Workspace;
  /** The dialog open on "Test bench", its Name field then holding `typed`. */
  const opened = (typed: string): { host: HTMLElement; name: HTMLInputElement; rename: HTMLButtonElement } => {
    const host = mount(() => createComponent(RenameWorkspaceDialog, { open: true, workspace, onClose: () => undefined }));
    const name = need(host, '[data-field="workspace-name"]', HTMLInputElement);
    expect(name.value).toBe("Test bench");
    name.value = typed;
    name.dispatchEvent(new InputEvent("input", { bubbles: true }));
    return { host, name, rename: need(host, '[data-action="confirm-rename"]', HTMLButtonElement) };
  };

  it("says a name left empty without Investigate and puts the focus in the Name field", async () => {
    const { host, name, rename } = opened("   ");
    rename.focus();
    rename.click();
    await vi.waitFor(() => { expect(alertText(host)).toBe("Give it a name."); });
    expect(host.querySelector('[data-action="investigate"]')).toBeNull();
    expect(document.activeElement).toBe(name);
    expect(name.getAttribute("aria-invalid")).toBe("true");
    expect(renameWorkspace).not.toHaveBeenCalled();
  });

  it("keeps Investigate for a refusal the server answers, and leaves the focus where it was", async () => {
    renameWorkspace.mockRejectedValue(new Error("No such workspace."));
    const { host, rename } = opened("Bistro");
    rename.focus();
    rename.click();
    await vi.waitFor(() => { expect(alertText(host)).toBe("No such workspace."); });
    expect(renameWorkspace).toHaveBeenCalledWith("test", "Bistro");
    expect(host.querySelector('[data-action="investigate"]')).not.toBeNull();
    expect(document.activeElement).toBe(rename);
  });

  it("drops Investigate when an empty name follows a refusal", async () => {
    renameWorkspace.mockRejectedValue(new Error("No such workspace."));
    const { host, name, rename } = opened("Bistro");
    rename.click();
    await vi.waitFor(() => { expect(host.querySelector('[data-action="investigate"]')).not.toBeNull(); });
    name.value = "";
    name.dispatchEvent(new InputEvent("input", { bubbles: true }));
    expect(alertText(host)).toBeNull();
    rename.click();
    await vi.waitFor(() => { expect(alertText(host)).toBe("Give it a name."); });
    expect(host.querySelector('[data-action="investigate"]')).toBeNull();
  });
});

describe("the New workspace dialog", () => {

  it("says a missing name without Investigate and puts the focus in the Name field", async () => {
    const host = mount(() => createComponent(NewWorkspaceDialog, { open: true, onClose: () => undefined }));
    const create = need(host, '[data-action="create-workspace"]', HTMLButtonElement);
    create.focus();
    create.click();
    await vi.waitFor(() => { expect(alertText(host)).toBe("Give it a name."); });
    expect(host.querySelector('[data-action="investigate"]')).toBeNull();
    const name = need(host, '[data-field="workspace-name"]', HTMLInputElement);
    expect(document.activeElement).toBe(name);
    expect(createWorkspace).not.toHaveBeenCalled();
    // Said directly under the Name field, which names it and is marked invalid for it alone.
    const said = host.querySelector('[role="alert"]');
    expect(said?.previousElementSibling?.contains(name)).toBe(true);
    expect(name.getAttribute("aria-describedby")).toBe(said?.id);
    expect(name.getAttribute("aria-invalid")).toBe("true");
    name.value = "D";
    name.dispatchEvent(new InputEvent("input", { bubbles: true }));
    expect(alertText(host)).toBeNull();
    expect(name.hasAttribute("aria-invalid") || name.hasAttribute("aria-describedby")).toBe(false);
  });

  it("hints at what each field takes, in this dialog's own words", () => {
    const host = mount(() => createComponent(NewWorkspaceDialog, { open: true, onClose: () => undefined }));
    expect(need(host, '[data-field="workspace-name"]', HTMLInputElement).placeholder).toBe("For example: Garden");
    expect(need(host, 'input[name="folder"]', HTMLInputElement).placeholder).toBe("Full path of a folder, or use Browse…");
  });

  it("keeps Investigate for a refusal the server answers", async () => {
    createWorkspace.mockRejectedValue(new Error("Could not create the folder: access denied."));
    const host = mount(() => createComponent(NewWorkspaceDialog, { open: true, onClose: () => undefined }));
    const name = need(host, '[data-field="workspace-name"]', HTMLInputElement);
    name.value = "Diet";
    name.dispatchEvent(new InputEvent("input", { bubbles: true }));
    need(host, '[data-action="create-workspace"]', HTMLButtonElement).click();
    await vi.waitFor(() => { expect(alertText(host)).toBe("Could not create the folder: access denied."); });
    expect(createWorkspace).toHaveBeenCalledWith("Diet", null);
    expect(host.querySelector('[data-action="investigate"]')).not.toBeNull();
    // A refusal naming no field: at the bottom, and the Name is not marked (newWorkspaceRefused.test.ts has the rest).
    const refusal = need(host, "[data-form-error]", HTMLElement);
    expect(need(host, 'input[name="folder"]', HTMLInputElement).compareDocumentPosition(refusal) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(name.hasAttribute("aria-invalid") || name.hasAttribute("aria-describedby")).toBe(false);
  });
});

describe("the plugin change dialog", () => {
  const change = (mode: "add" | "remove") => ({ mode, workspace: "dev", workspaceName: "Dev", plugin: "git", name: "Git", nameOf: (id: string) => id });

  it("confirms a removal with a danger button that names the act", () => {
    const host = mount(() => createComponent(PluginChangeDialog, { change: change("remove"), onClose: () => undefined }));
    const confirm = need(host, '[data-action="confirm-remove"]', HTMLButtonElement);
    expect(confirm.dataset.tone).toBe("danger");
    expect(confirm.textContent).toBe("Remove");
  });

  it("keeps the primary button for an add", () => {
    const host = mount(() => createComponent(PluginChangeDialog, { change: change("add"), onClose: () => undefined }));
    expect(need(host, '[data-action="confirm-add"]', HTMLButtonElement).dataset.tone).toBe("primary");
  });
});

describe("a failed plugin's reason", () => {
  it("wraps inside its box, a long path broken anywhere, with no scroll of its own", () => {
    const reason = String.raw`could not start C:\projects\target\agent\debug\papote-plugin-runner.exe: the file is missing`;
    const host = mount(() => createComponent(PluginFailed, { workspace: "dev", id: "wiki", name: "Wiki", error: reason }));
    const box = need(host, "[data-plugin-failed-reason]", HTMLPreElement);
    expect(box.textContent).toBe(reason);
    const classes = box.className.split(/\s+/);
    expect(classes).toEqual(expect.arrayContaining(["whitespace-pre-wrap", "[overflow-wrap:anywhere]", "max-inline-full"]));
    expect(classes).not.toContain("whitespace-pre");
    expect(classes).not.toContain("overflow-auto");
  });
});

describe("Settings' log memory select", () => {
  it("is not held to a number field's width", () => {
    const host = mount(() => createComponent(LogSettings, {}));
    const select = need(host, '[data-setting="logMaxMib"]', HTMLSelectElement);
    // WS_UNIT sizes what it holds to 6.5rem, which cut "8 MB (default)".
    expect(select.closest("span, label")).toBeNull();
    expect(select.classList.contains("max-inline-full")).toBe(true);
    expect(Array.from(select.options, (o) => o.textContent)).toContain("8 MB (default)");
    // The number field above keeps its unit and its width.
    expect(need(host, '[data-setting="logMaxLines"]', HTMLInputElement).closest("label")).not.toBeNull();
  });
});

describe("the boot screen's failure", () => {
  it("offers Try again, and says Trying again… while it does", () => {
    const status = { step: "server", phase: { kind: "failed", failure: { reason: "The port is in use." } }, log: [], logFile: null };
    const [retrying, setRetrying] = createSignal(false);
    const boot = { status: () => status, slow: () => false, waiting: () => null, retrying, retry: () => Promise.resolve(), openLogs: () => Promise.resolve(), actionError: () => null } as unknown as Boot;
    const host = mount(() => createComponent(BootPanel, { boot }));
    const button = need(host, '[data-boot-action="retry"]', HTMLButtonElement);
    expect(button.textContent).toBe("Try again");
    setRetrying(true);
    expect(button.textContent).toBe("Trying again…");
    expect(button.disabled).toBe(true);
  });
});

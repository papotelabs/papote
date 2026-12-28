// @vitest-environment jsdom
// The conversation dialogs' footers (ui/dock): Rename, Edit tags and the bulk Delete put their
// buttons in the library's DialogFooter, as Confirm does: Cancel first and in the normal emphasis,
// then the main action, both of the default size.

import type { Conversation } from "@bindings/Conversation";
import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it } from "vitest";

const { TagsDialog } = await import("../src/ui/dock/TagsDialog");
const { RenameConversationDialog } = await import("../src/ui/dock/RenameDialog");
const { BulkDeleteDialog } = await import("../src/ui/dock/BulkItems");

beforeAll(() => {
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function mount(view: () => JSX.Element): void {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(view, host);
}

const none = () => undefined;
const conversation = { id: "c_1", title: "Fix the build", tags: ["bug"] } as unknown as Conversation;

describe("the conversation dialogs' footers", () => {
  it.each([
    ["rename-conversation", ["cancel-rename", "confirm-rename"], () => createComponent(RenameConversationDialog, { open: true, conversation, onClose: none })],
    ["conversation-tags", ["cancel-tags", "confirm-tags"], () => createComponent(TagsDialog, { open: true, conversation, onClose: none })],
    ["bulk-delete", ["cancel-delete", "confirm-delete"], () => createComponent(BulkDeleteDialog, { open: true, count: 2, onConfirm: none, onClose: none })],
  ] as const)("%s: Cancel then the action, in the footer, one size", (dialog, actions, view) => {
    mount(view);
    const foot = document.querySelector<HTMLElement>(`[data-dialog="${dialog}"] .ui-dialog-foot`);
    const buttons = [...(foot?.querySelectorAll<HTMLButtonElement>("button") ?? [])];
    expect(buttons.map((b) => b.dataset.action)).toEqual(actions);
    expect(new Set(buttons.map((b) => b.dataset.size))).toEqual(new Set(["small"]));
    expect(buttons[0]?.dataset.tone).toBe("neutral");
  });
});

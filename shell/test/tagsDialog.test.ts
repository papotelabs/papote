// @vitest-environment jsdom
// The tags dialog (ui/dock/TagsDialog.tsx): it opens with the conversation's tags, normalises a
// typed tag, saves the whole list through `conversation.setTags` and closes, or says the server's
// refusal under the field and stays open.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";

const request = vi.fn<(method: string, params: Record<string, unknown>) => Promise<unknown>>();
const { TagsDialog } = await import("../src/ui/dock/TagsDialog");
const { connection } = await import("../src/state/client");
vi.spyOn(connection, "request").mockImplementation(((method: string, params: Record<string, unknown>) => request(method, params)));

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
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
  request.mockReset();
});

const flush = async () => { for (let i = 0; i < 4; i++) await new Promise((r) => setTimeout(r, 0)); };

async function mount(tags: string[], onClose: () => void): Promise<void> {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(TagsDialog, { open: true, conversation: { id: "c_1", tags }, onClose }), host);
  await flush();
}

const field = () => {
  const input = document.querySelector<HTMLInputElement>('[data-dialog="conversation-tags"] input');
  if (!input) throw new Error("no tag field");
  return input;
};
const chips = () => [...document.querySelectorAll<HTMLElement>('[data-dialog="conversation-tags"] [data-tag]')].map((el) => el.dataset.tag);
const addTag = (text: string) => {
  const input = field();
  input.value = text;
  input.dispatchEvent(new InputEvent("input", { bubbles: true }));
  input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
};
const save = () => { document.querySelector<HTMLButtonElement>('[data-action="confirm-tags"]')?.click(); };
const calls = () => request.mock.calls.filter(([m]) => m === "conversation.setTags").map(([, p]) => p);

describe("the tags dialog", () => {
  it("opens with the current tags and saves the whole list, a typed tag normalised", async () => {
    request.mockResolvedValue({ conversation: { id: "c_1", tags: ["bug", "needs-review"] } });
    const onClose = vi.fn();
    await mount(["bug"], onClose);
    expect(chips()).toEqual(["bug"]);
    addTag("Needs Review");
    await flush();
    expect(chips()).toEqual(["bug", "needs-review"]);
    save();
    await flush();
    expect(calls()).toEqual([{ conversation: "c_1", tags: ["bug", "needs-review"] }]);
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("clears every tag with an empty list", async () => {
    request.mockResolvedValue({ conversation: { id: "c_1", tags: [] } });
    const onClose = vi.fn();
    await mount(["bug"], onClose);
    document.querySelector<HTMLButtonElement>('[data-tag="bug"] button')?.click();
    await flush();
    save();
    await flush();
    expect(calls()).toEqual([{ conversation: "c_1", tags: [] }]);
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("says the server's refusal under the field and stays open", async () => {
    request.mockRejectedValue(new RpcFailure({ code: codes.invalidParams, message: "a tag is over 32 characters", data: undefined }));
    const onClose = vi.fn();
    await mount(["bug"], onClose);
    save();
    await flush();
    const alert = document.querySelector<HTMLElement>('[data-dialog="conversation-tags"] [role="alert"]');
    expect(alert?.textContent).toBe("These tags are refused: a tag is over 32 characters");
    expect(field().getAttribute("aria-invalid")).toBe("true");
    expect(onClose).not.toHaveBeenCalled();
    // Changing the list clears the error.
    addTag("ui");
    await flush();
    expect(document.querySelector('[data-dialog="conversation-tags"] [role="alert"]')).toBeNull();
  });
});

// @vitest-environment jsdom
// Typed text of the panel's forms kept as a draft (state/kept.ts): the New conversation form's
// message per place (Home or a workspace), kept by Back and removed by Cancel and Start; a prepared
// conversation's edited task and Reject's reason, per conversation, gone once sent or cancelled;
// the rename and tags dialogs' text, gone when cancelled.

import type { Conversation } from "@bindings/Conversation";
import { createComponent, createSignal, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

const fakes = vi.hoisted(() => ({
  start: vi.fn<(...args: unknown[]) => Promise<string>>(() => Promise.resolve("c_new")),
  send: vi.fn<(conversation: string, text: string) => Promise<void>>(() => Promise.resolve()),
  reject: vi.fn<(conversation: string, reason: string) => Promise<number>>(() => Promise.resolve(5000)),
  rename: vi.fn<(conversation: string, title: string) => Promise<void>>(() => Promise.resolve()),
}));

vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  startConversation: fakes.start,
  sendMessage: fakes.send,
  rejectConversation: fakes.reject,
  renameConversation: fakes.rename,
  useWorkspace: () => () => ({ status: "ready", error: null, errorCode: null, data: undefined }),
}));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: undefined }),
}));
vi.mock("../src/state/router", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/router")>()),
  navigate: () => undefined,
}));
vi.mock("../src/ui/dock/AgentChip", () => ({ AgentChip: () => null }));
vi.mock("../src/ui/dock/OwnFolderSwitch", () => ({ OwnFolderSwitch: () => null }));
vi.mock("../src/ui/plugins/WandButton", () => ({ WandButton: () => null }));
vi.mock("../src/ui/dock/ReviewSetup", () => ({ ReviewSetup: () => null }));

const { StartForm } = await import("../src/ui/dock/StartForm");
const { ReviewPanel } = await import("../src/ui/dock/ReviewPanel");
const { RenameConversationDialog, renameDrafts } = await import("../src/ui/dock/RenameDialog");
const { TagsDialog, tagsDrafts } = await import("../src/ui/dock/TagsDialog");
const { preparedReview } = await import("../src/ui/dock/suggestion");

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});
beforeEach(() => { localStorage.clear(); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; for (const f of Object.values(fakes)) f.mockClear(); });

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };

/** Draws `view()` again each time what it reads changes, as a switch of place or conversation does. */
function draw(view: () => JSX.Element): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => view as unknown as JSX.Element, host);
  return host;
}

function type(el: HTMLInputElement | HTMLTextAreaElement | null | undefined, value: string): void {
  if (!el) throw new Error("no field");
  el.value = value;
  el.dispatchEvent(new InputEvent("input", { bubbles: true }));
}

const button = (host: HTMLElement, text: string) => Array.from(host.querySelectorAll<HTMLButtonElement>("button")).find((b) => b.textContent === text);

describe("the New conversation form's message", () => {
  it("is kept per place through Back, comes back when the form opens again, and goes on Cancel", () => {
    const [frame, setFrame] = createSignal<string | null>("dev");
    const [shown, setShown] = createSignal(true);
    const host = draw(() => (shown() ? createComponent(StartForm, { get frame() { return frame(); }, onCancel: () => { setShown(false); }, onStarted: () => undefined }) : null));
    const box = () => host.querySelector<HTMLTextAreaElement>("textarea");
    type(box(), "fix the login");
    setFrame(null);
    expect(box()?.value).toBe("");
    setFrame("dev");
    expect(box()?.value).toBe("fix the login");
    host.querySelector<HTMLButtonElement>(".back-btn")?.click();
    setShown(true);
    expect(box()?.value).toBe("fix the login");
    button(host, "Cancel")?.click();
    setShown(true);
    expect(box()?.value).toBe("");
  });

  it("goes once the conversation started", async () => {
    const host = draw(() => createComponent(StartForm, { frame: "ops", onCancel: () => undefined, onStarted: () => undefined }));
    type(host.querySelector("textarea"), "hello");
    host.querySelector("form")?.requestSubmit();
    await flush();
    expect(fakes.start).toHaveBeenCalled();
    dispose?.();
    const again = draw(() => createComponent(StartForm, { frame: "ops", onCancel: () => undefined, onStarted: () => undefined }));
    expect(again.querySelector("textarea")?.value).toBe("");
  });
});

const prepared = (id: string) => ({
  id, workspace: "dev", title: "Review", tags: [], state: "your-turn", agent: "rust.reviewer", provider: "demo", model: "demo",
  effort: null, approvalMode: "ask-every", costMicros: 0, messageCount: 0, createdAt: 0, updatedAt: 0,
  nextMessage: "Review crate x", preparedBy: { conversation: "c_caller", agent: "rust.writer", sharedFolder: true },
}) as unknown as Conversation;

describe("a prepared conversation's review", () => {
  it("keeps the edited task and Reject's reason per conversation, the panel reused for the next", () => {
    const [conversation, setConversation] = createSignal(prepared("c_r1"));
    const host = draw(() => {
      const c = conversation();
      const review = preparedReview(c);
      return review === null ? null : createComponent(ReviewPanel, { conversation: c, review, frame: "dev", workspaceFolder: null });
    });
    const task = () => host.querySelector<HTMLTextAreaElement>("textarea[data-review-task]");
    type(task(), "Review crate y");
    host.querySelector<HTMLButtonElement>('[data-action="reject-review"]')?.click();
    type(host.querySelector<HTMLInputElement>("input[data-review-reason]"), "not needed");
    setConversation(prepared("c_r2"));
    expect(task()?.value).toBe("Review crate x");
    expect(host.querySelector("[data-review-reject]")).toBeNull();
    setConversation(prepared("c_r1"));
    expect(task()?.value).toBe("Review crate y");
    expect(host.querySelector<HTMLInputElement>("input[data-review-reason]")?.value).toBe("not needed");
    host.querySelector<HTMLButtonElement>('[data-action="cancel-reject"]')?.click();
    expect(host.querySelector("[data-review-reject]")).toBeNull();
    host.querySelector<HTMLButtonElement>('[data-action="reject-review"]')?.click();
    expect(host.querySelector<HTMLInputElement>("input[data-review-reason]")?.value).toBe("");
  });

  it("forgets the edited task once sent", async () => {
    const host = draw(() => {
      const c = prepared("c_r3");
      const review = preparedReview(c);
      return review === null ? null : createComponent(ReviewPanel, { conversation: c, review, frame: "dev", workspaceFolder: null });
    });
    type(host.querySelector<HTMLTextAreaElement>("textarea[data-review-task]"), "Edited");
    host.querySelector<HTMLButtonElement>('[data-action="send-review"]')?.click();
    await flush();
    expect(fakes.send).toHaveBeenCalledWith("c_r3", "Edited");
    expect(localStorage.getItem("papote.ui.dock.review.task:c_r3")).toBeNull();
  });
});

describe("the rename and tags dialogs", () => {
  it("open with the text kept from before a reload; closing, by anyone, forgets it", () => {
    const c = { ...prepared("c_n1"), title: "Old" };
    // What a dialog open as the page went away left.
    renameDrafts.set("c_n1", "New title");
    const [open, setOpen] = createSignal(true);
    const host = draw(() => createComponent(RenameConversationDialog, { get open() { return open(); }, conversation: c, onClose: () => { setOpen(false); } }));
    const field = () => document.querySelector<HTMLInputElement>('input[data-field="conversation-title"]');
    expect(field()?.value).toBe("New title");
    type(field(), "Newer title");
    expect(renameDrafts.get("c_n1")).toBe("Newer title");
    // Closed by its owner (no Cancel): a cancel all the same.
    setOpen(false);
    expect(renameDrafts.get("c_n1")).toBeNull();
    setOpen(true);
    expect(field()?.value).toBe("Old");
    type(field(), "Typed");
    button(host, "Cancel")?.click();
    expect(renameDrafts.get("c_n1")).toBeNull();
    setOpen(true);
    type(field(), "Typed again");
    dispose?.();
    dispose = undefined;
    expect(renameDrafts.get("c_n1")).toBeNull();
  });

  it("starts the tags dialog from the conversation's tags after its owner closed it, whatever was changed", () => {
    const c = { id: "c_t1", tags: ["ui"] };
    // What a dialog open as the page went away left: it opens with it.
    tagsDrafts.set("c_t1", ["ui", "bugfix"]);
    const [open, setOpen] = createSignal(true);
    draw(() => createComponent(TagsDialog, { get open() { return open(); }, conversation: c, onClose: () => { setOpen(false); } }));
    const shows = (tag: string) => document.querySelector('[data-dialog="conversation-tags"]')?.textContent.includes(tag) === true;
    expect(shows("bugfix")).toBe(true);
    setOpen(false);
    expect(tagsDrafts.get("c_t1")).toBeNull();
    setOpen(true);
    expect(shows("bugfix")).toBe(false);
    expect(shows("ui")).toBe(true);
  });
});

// @vitest-environment jsdom
// A conversation an agent prepared (`papote.call_agent`, mode `new`; ui/dock/ReviewPanel.tsx): while
// its task is unsent, a review panel stands in the composer's place with who prepared it, what it
// runs with, where it works and the task to edit; its Send sends the edited text. The composer
// neither takes the task into its box nor offers it as a "Next" chip.

import type { Conversation } from "@bindings/Conversation";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { offeredSuggestion, preparedReview, proposedTask } from "../src/ui/dock/suggestion";

const fakes = vi.hoisted(() => ({
  send: vi.fn<(conversation: string, text: string, attachments?: unknown[]) => Promise<void>>(() => Promise.resolve()),
}));

vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  sendMessage: fakes.send,
}));

const { ReviewPanel } = await import("../src/ui/dock/ReviewPanel");
const { Composer } = await import("../src/ui/dock/Composer");
const { draftOf } = await import("../src/state/drafts");

const by = { conversation: "c_caller", agent: "rust.writer", sharedFolder: true };
const prepared = {
  id: "c_r", workspace: "dev", title: "Review the fix", tags: [], state: "your-turn", agent: "rust.reviewer", provider: "demo", model: "demo",
  effort: null, approvalMode: "ask-every", modelChosen: false, effortChosen: false, costMicros: 0, messageCount: 0, createdAt: 0, updatedAt: 0,
  nextMessage: "Review the change in crate x", preparedBy: by,
  workingFolder: { plugin: "git", path: ".papote/work/fix", label: "worktree papote/fix" },
} as unknown as Conversation;

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; fakes.send.mockClear(); });

const flush = async () => { for (let i = 0; i < 3; i++) await new Promise((r) => setTimeout(r, 0)); };

function mount(conversation: Conversation): HTMLElement {
  const review = preparedReview(conversation);
  if (review === null) throw new Error("no review");
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(ReviewPanel, { conversation, review, frame: "dev", workspaceFolder: "C:\\work\\dev" }), host);
  return host;
}

describe("preparedReview", () => {
  it("is who prepared it and its task while the task is unsent", () => {
    expect(preparedReview({ preparedBy: by, nextMessage: "Go", messageCount: 0, state: "your-turn" })).toEqual({ by, task: "Go" });
    expect(preparedReview({ preparedBy: by, nextMessage: "Go", messageCount: 0, state: "done" })).toEqual({ by, task: "Go" });
  });

  it("is nothing for another conversation, once the task went, or while it is ended", () => {
    expect(preparedReview({ nextMessage: "Go", messageCount: 0, state: "your-turn" })).toBeNull();
    // The server clears the task on the first send, and keeps `preparedBy`.
    expect(preparedReview({ preparedBy: by, messageCount: 0, state: "working" })).toBeNull();
    expect(preparedReview({ preparedBy: by, messageCount: 0, state: "your-turn" })).toBeNull();
    expect(preparedReview({ preparedBy: by, nextMessage: "  ", messageCount: 0, state: "your-turn" })).toBeNull();
    // A later suggestion of the provider is no task to review.
    expect(preparedReview({ preparedBy: by, nextMessage: "Run the tests", messageCount: 4, state: "your-turn" })).toBeNull();
    expect(preparedReview({ preparedBy: by, nextMessage: "Go", messageCount: 0, state: "working" })).toBeNull();
    expect(preparedReview({ preparedBy: by, nextMessage: "Go", messageCount: 0, state: "ended" })).toBeNull();
  });
});

describe("the task of a prepared conversation and the composer", () => {
  it("is never the Next chip while unsent, and a later suggestion is offered as any other", () => {
    expect(offeredSuggestion(prepared, "", undefined)).toBeNull();
    expect(offeredSuggestion({ ...prepared, messageCount: 2, nextMessage: "Run the tests" }, "", undefined)).toBe("Run the tests");
    expect(proposedTask(prepared)).toBeNull();
  });

  it("is not put in the composer's box", async () => {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(Composer, { conversation: prepared }), host);
    await flush();
    expect(host.querySelector("[data-next-message]")).toBeNull();
    expect(host.querySelector("[data-proposed-by]")).toBeNull();
    expect(draftOf("c_r")).toBe("");
  });
});

describe("the review panel", () => {
  it("is a labelled region that says who prepared it, with a link to that conversation", () => {
    const host = mount(prepared);
    const region = host.querySelector("section[data-review='c_r']");
    const title = document.getElementById(region?.getAttribute("aria-labelledby") ?? "");
    expect(title?.textContent).toBe("Review before sending");
    const lead = host.querySelector("[data-review-by]");
    expect(lead?.textContent).toBe("Prepared by rust.writer. Nothing runs until you send the task.");
    const link = host.querySelector<HTMLAnchorElement>('[data-action="open-preparer"]');
    expect(link?.textContent).toBe("rust.writer");
    expect(link?.getAttribute("href")).toContain("c=c_caller");
  });

  it("shows what it runs with in the agent chip, its approval level, and the folder it shares", () => {
    const host = mount(prepared);
    const chip = host.querySelector('[data-review-fact="runs-with"] [data-action="agent-chip"]');
    expect(chip?.querySelector('[data-chip="agent"]')?.textContent).toBe("rust.reviewer");
    expect(chip?.getAttribute("aria-controls")).toBe("review-pame-c_r");
    expect(host.querySelector('[data-review-fact="approval"]')?.getAttribute("data-approval")).toBe("ask-every");
    const where = host.querySelector('[data-review-fact="works-in"]');
    expect(where?.getAttribute("data-work-place")).toBe("shared");
    expect(where?.textContent).toContain(".papote/work/fix");
    expect(where?.textContent).toContain("shared with the conversation that prepared this one");
    expect(where?.querySelector('[data-action="working-folder-chip"]')?.hasAttribute("data-shared")).toBe(true);
  });

  it("says the workspace folder, or a folder of its own still to be made", () => {
    const inWorkspace = mount({ ...prepared, workingFolder: undefined, preparedBy: { ...by, sharedFolder: false } });
    const where = inWorkspace.querySelector('[data-review-fact="works-in"]');
    expect(where?.getAttribute("data-work-place")).toBe("workspace");
    expect(where?.textContent).toBe("The workspace folderC:\\work\\dev");
    dispose?.();
    const own = mount({ ...prepared, id: "c_o", workingFolder: undefined, ownWorkingFolder: true });
    expect(own.querySelector('[data-review-fact="works-in"]')?.getAttribute("data-work-place")).toBe("own-pending");
  });

  it("holds the task in a labelled box, and sends the edited text only when Send is pressed", async () => {
    const host = mount(prepared);
    const box = host.querySelector<HTMLTextAreaElement>("textarea[data-review-task]");
    expect(box?.value).toBe("Review the change in crate x");
    expect(box?.closest("label")?.querySelector(".ui-field-label")?.textContent).toBe("Task");
    expect(box?.rows).toBeGreaterThanOrEqual(10);
    await flush();
    expect(fakes.send).not.toHaveBeenCalled();
    if (!box) throw new Error("no box");
    box.value = "Review the change in crate x, and its tests";
    box.dispatchEvent(new InputEvent("input", { bubbles: true }));
    host.querySelector<HTMLButtonElement>('[data-action="send-review"]')?.click();
    await flush();
    expect(fakes.send).toHaveBeenCalledTimes(1);
    expect(fakes.send.mock.calls[0]?.slice(0, 2)).toEqual(["c_r", "Review the change in crate x, and its tests"]);
    // The composer's draft was never the task's place.
    expect(draftOf("c_r")).toBe("");
  });

  it("does not send an emptied task, and says a refusal", async () => {
    const host = mount({ ...prepared, id: "c_e" });
    const box = host.querySelector<HTMLTextAreaElement>("textarea[data-review-task]");
    const send = host.querySelector<HTMLButtonElement>('[data-action="send-review"]');
    if (!box || !send) throw new Error("no form");
    box.value = "  ";
    box.dispatchEvent(new InputEvent("input", { bubbles: true }));
    expect(send.disabled).toBe(true);
    box.value = "Go";
    box.dispatchEvent(new InputEvent("input", { bubbles: true }));
    fakes.send.mockRejectedValueOnce(new Error("the conversation has ended"));
    send.click();
    await flush();
    expect(host.querySelector("[data-review-error]")?.textContent).toContain("the conversation has ended");
    expect(box.value).toBe("Go");
    // A refusal leaves the task to edit and send again.
    expect(box.readOnly).toBe(false);
    expect(send.disabled).toBe(false);
  });

  it("takes no typing while Send runs, and keeps the sent task unsendable until the review closes", async () => {
    const host = mount({ ...prepared, id: "c_s" });
    const box = host.querySelector<HTMLTextAreaElement>("textarea[data-review-task]");
    const send = host.querySelector<HTMLButtonElement>('[data-action="send-review"]');
    if (!box || !send) throw new Error("no form");
    box.value = "Review crate x";
    box.dispatchEvent(new InputEvent("input", { bubbles: true }));
    let accept: () => void = () => undefined;
    fakes.send.mockImplementationOnce(() => new Promise<void>((resolve) => { accept = resolve; }));
    send.click();
    await flush();
    // Pending: what would be typed now would be lost when the edit is forgotten.
    expect(box.readOnly).toBe(true);
    expect(send.disabled).toBe(true);
    accept();
    await flush();
    // Sent, and the conversation's patch not applied yet: the box keeps the sent text, and
    // neither Send nor Ctrl+Enter sends the prepared task again.
    expect(box.value).toBe("Review crate x");
    expect(box.readOnly).toBe(true);
    expect(send.disabled).toBe(true);
    send.click();
    box.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true }));
    await flush();
    expect(fakes.send).toHaveBeenCalledTimes(1);
    expect(fakes.send.mock.calls[0]?.slice(0, 2)).toEqual(["c_s", "Review crate x"]);
  });
});

// @vitest-environment jsdom
// A conversation an agent prepared (`papote.call_agent`, mode `new`; ui/dock/ReviewPanel.tsx): while
// its task is unsent, a review panel stands in the composer's place with who prepared it, what it
// runs with, where it works and the task to edit; its Send sends the edited text. The composer
// neither takes the task into its box nor offers it as a "Next" chip.

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { Conversation } from "@bindings/Conversation";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { offeredSuggestion, preparedReview, proposedTask } from "../src/ui/dock/suggestion";

const fakes = vi.hoisted(() => ({
  send: vi.fn<(conversation: string, text: string, attachments?: unknown[]) => Promise<void>>(() => Promise.resolve()),
  rename: vi.fn<(conversation: string, title: string) => Promise<void>>(() => Promise.resolve()),
  tags: vi.fn<(conversation: string, tags: readonly string[]) => Promise<void>>(() => Promise.resolve()),
  place: vi.fn<(conversation: string, place: string) => Promise<void>>(() => Promise.resolve()),
  reject: vi.fn<(conversation: string, reason: string) => Promise<number>>(() => Promise.resolve(5000)),
  choose: vi.fn<(conversation: string, patch: unknown) => Promise<void>>(() => Promise.resolve()),
}));

vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  sendMessage: fakes.send,
  renameConversation: fakes.rename,
  setConversationTags: fakes.tags,
  setWorkPlace: fakes.place,
  rejectConversation: fakes.reject,
}));

vi.mock("../src/state/choices", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/choices")>()),
  chooseFor: fakes.choose,
}));

const { ReviewPanel } = await import("../src/ui/dock/ReviewPanel");
const { Composer } = await import("../src/ui/dock/Composer");
const { draftOf } = await import("../src/state/drafts");
const { setChoices } = await import("../src/state/choices");
const { toasts } = await import("../src/state/toasts");
const { normalTags, placesOffered, wirePlace } = await import("../src/state/review");

const by = { conversation: "c_caller", agent: "rust.writer", sharedFolder: true };
const prepared = {
  id: "c_r", workspace: "dev", title: "Review the fix", tags: [], state: "your-turn", agent: "rust.reviewer", provider: "demo", model: "demo",
  effort: null, approvalMode: "ask-every", modelChosen: false, effortChosen: false, costMicros: 0, messageCount: 0, createdAt: 0, updatedAt: 0,
  nextMessage: "Review the change in crate x", preparedBy: by,
  workingFolder: { plugin: "git", path: ".papote/work/fix", label: "worktree papote/fix" },
} as unknown as Conversation;

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  for (const f of Object.values(fakes)) f.mockClear();
});

const options = {
  agents: [{ name: "assistant", label: "Assistant" }, { name: "rust.reviewer", label: "rust.reviewer" }, { name: "rust.writer", label: "rust.writer" }],
  providers: [
    { id: "demo", label: "Demo", kind: "demo", reason: null, defaultModel: "demo", models: [{ id: "demo", label: "demo", takesEffort: false, takesImages: false, defaultEffort: null }] },
    {
      id: "anthropic", label: "Anthropic", kind: "api", reason: null, defaultModel: "opus",
      models: [{ id: "opus", label: "Opus", takesEffort: true, takesImages: true, defaultEffort: "high" }],
    },
  ],
} as unknown as ChoiceOptions;

/** Picks `value` in the review's select named `name`, as the person would. */
function pick(host: HTMLElement, name: string, value: string): HTMLSelectElement {
  const select = host.querySelector<HTMLSelectElement>(`select[data-review-pick="${name}"]`);
  if (!select) throw new Error(`no ${name} picker`);
  select.value = value;
  select.dispatchEvent(new Event("change", { bubbles: true }));
  return select;
}

const optionValues = (select: HTMLSelectElement | null) => [...(select?.options ?? [])].map((o) => o.value);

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
    expect(lead?.textContent).toBe("Prepared by Rust writer. Nothing runs until you send the task.");
    const link = host.querySelector<HTMLAnchorElement>('[data-action="open-preparer"]');
    expect(link?.textContent).toBe("Rust writer");
    expect(link?.getAttribute("href")).toContain("c=c_caller");
  });

  it("shows one labelled picker each for what it runs with, its approval level, and the folder it shares", () => {
    setChoices({ status: "ready", error: null, options });
    const host = mount(prepared);
    const row = host.querySelector('[data-review-fact="runs-with"]');
    const picked = (name: string) => row?.querySelector<HTMLSelectElement>(`select[data-review-pick="${name}"]`);
    expect(picked("agent")?.value).toBe("rust.reviewer");
    expect(picked("agent")?.closest("label")?.textContent).toContain("Agent");
    expect(picked("provider")?.value).toBe("demo");
    expect(optionValues(picked("provider") ?? null)).toEqual(["demo", "anthropic"]);
    expect(picked("model")?.value).toBe("demo");
    // The demo model takes no effort: the picker is off, and says so.
    expect(picked("effort")?.disabled).toBe(true);
    expect(picked("approval")?.value).toBe("ask-every");
    expect(host.querySelector('[data-review-fact="approval"]')?.getAttribute("data-approval")).toBe("ask-every");
    // The chip and its hint are gone.
    expect(host.querySelector('[data-action="agent-chip"]')).toBeNull();
    const where = host.querySelector('[data-review-fact="works-in"]');
    expect(where?.getAttribute("data-work-place")).toBe("shared");
    expect(where?.querySelector<HTMLSelectElement>('select[data-review-pick="place"]')?.value).toBe("shared");
    expect(where?.textContent).toContain(".papote/work/fix");
    expect(where?.textContent).toContain("shared with the conversation that prepared this one");
    expect(where?.querySelector('[data-action="working-folder-chip"]')?.hasAttribute("data-shared")).toBe(true);
  });

  it("says the workspace folder, or a folder of its own still to be made", () => {
    const inWorkspace = mount({ ...prepared, workingFolder: undefined, preparedBy: { ...by, sharedFolder: false } });
    const where = inWorkspace.querySelector('[data-review-fact="works-in"]');
    expect(where?.getAttribute("data-work-place")).toBe("workspace");
    expect(where?.querySelector("[data-review-place]")?.textContent).toBe("C:\\work\\dev");
    // No plugin makes folders and the preparer's is not known: only the workspace folder is offered.
    expect(optionValues(where?.querySelector<HTMLSelectElement>('select[data-review-pick="place"]') ?? null)).toEqual(["workspace"]);
    dispose?.();
    const own = mount({ ...prepared, id: "c_o", workingFolder: undefined, ownWorkingFolder: true });
    expect(own.querySelector('[data-review-fact="works-in"]')?.getAttribute("data-work-place")).toBe("own-pending");
  });

  it("holds the task in a labelled box, and sends the edited text only when Send is pressed", async () => {
    const host = mount(prepared);
    const box = host.querySelector<HTMLTextAreaElement>("textarea[data-review-task]");
    expect(box?.value).toBe("Review the change in crate x");
    expect(box?.closest("label")?.querySelector(".ui-field-label")?.textContent).toBe("Task");
    // Three rows, growing with the task (lib/autoGrow.ts).
    expect(box?.rows).toBe(3);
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
    // Shift+Enter is a new line and Enter while an IME composes is its own; Enter sends, once when pressed twice.
    const key = (init: KeyboardEventInit) => { box.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true, ...init })); };
    key({ shiftKey: true });
    key({ isComposing: true });
    expect(fakes.send).not.toHaveBeenCalled();
    key({});
    key({});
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
    key({ ctrlKey: true });
    await flush();
    expect(fakes.send).toHaveBeenCalledTimes(1);
    expect(fakes.send.mock.calls[0]?.slice(0, 2)).toEqual(["c_s", "Review crate x"]);
  });
});

describe("the review's setup, saved at once", () => {
  it("renames it when the title field commits a new title, and not for a blank or the same one", async () => {
    const host = mount({ ...prepared, id: "c_t" });
    const field = host.querySelector<HTMLInputElement>('input[data-review-field="title"]');
    if (!field) throw new Error("no title field");
    expect(field.value).toBe("Review the fix");
    const commit = (text: string) => {
      field.value = text;
      field.dispatchEvent(new InputEvent("input", { bubbles: true }));
      field.dispatchEvent(new Event("change", { bubbles: true }));
    };
    commit("   ");
    commit("Review the fix");
    await flush();
    expect(fakes.rename).not.toHaveBeenCalled();
    commit("  Review the fix in crate x ");
    await flush();
    expect(fakes.rename).toHaveBeenCalledWith("c_t", "Review the fix in crate x");
  });

  it("names the effort not set by the level the model then runs at, never \"default\"", () => {
    setChoices({ status: "ready", error: null, options });
    const host = mount({ ...prepared, id: "c_e", provider: "anthropic", model: "opus", effort: null });
    const select = host.querySelector<HTMLSelectElement>('select[data-review-pick="effort"]');
    expect(select?.value).toBe("");
    expect(select?.options[0]?.textContent).toBe("Not set (High)");
    expect(select?.textContent).not.toMatch(/default/i);
  });

  it("saves each picker with conversation.choose, an effort not set as null", async () => {
    setChoices({ status: "ready", error: null, options });
    const host = mount({ ...prepared, id: "c_p", provider: "anthropic", model: "opus", effort: "high" });
    pick(host, "agent", "rust.writer");
    pick(host, "provider", "demo");
    pick(host, "effort", "");
    pick(host, "approval", "never");
    await flush();
    expect(fakes.choose.mock.calls).toEqual([
      ["c_p", { agent: "rust.writer" }],
      ["c_p", { provider: "demo" }],
      ["c_p", { effort: null }],
      ["c_p", { approvalMode: "never" }],
    ]);
  });

  it("says a refused change where Send's failures are, and shows the value it had", async () => {
    setChoices({ status: "ready", error: null, options });
    const host = mount({ ...prepared, id: "c_f" });
    fakes.choose.mockRejectedValueOnce(new Error("unknown agent"));
    const select = pick(host, "agent", "rust.writer");
    await flush();
    expect(host.querySelector("[data-review-error]")?.textContent).toContain("unknown agent");
    expect(select.value).toBe("rust.reviewer");
  });

  it("moves it to the workspace folder with conversation.setWorkPlace", async () => {
    const host = mount({ ...prepared, id: "c_w" });
    pick(host, "place", "workspace");
    await flush();
    expect(fakes.place).toHaveBeenCalledWith("c_w", "workspace");
  });

  it("adds and removes tags with conversation.setTags, as the server keeps them", async () => {
    const host = mount({ ...prepared, id: "c_g", tags: ["review"] });
    const field = host.querySelector<HTMLInputElement>('[data-review-field="tags"] input');
    if (!field) throw new Error("no tag field");
    field.value = "Crate X";
    field.dispatchEvent(new InputEvent("input", { bubbles: true }));
    field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await flush();
    expect(fakes.tags).toHaveBeenLastCalledWith("c_g", ["review", "crate-x"]);
    host.querySelector<HTMLButtonElement>('[data-tag="review"] button')?.click();
    await flush();
    expect(fakes.tags).toHaveBeenLastCalledWith("c_g", []);
  });
});

describe("Reject", () => {
  it("asks for an optional reason in place, and Cancel puts it away without rejecting", async () => {
    const host = mount({ ...prepared, id: "c_x" });
    expect(host.querySelector("[data-review-reject]")).toBeNull();
    host.querySelector<HTMLButtonElement>('[data-action="reject-review"]')?.click();
    await flush();
    const question = host.querySelector("[data-review-reject]");
    expect(question?.querySelector("label")?.textContent).toContain("Reason (optional), told to rust.writer");
    host.querySelector<HTMLButtonElement>('[data-action="cancel-reject"]')?.click();
    await flush();
    expect(host.querySelector("[data-review-reject]")).toBeNull();
    expect(fakes.reject).not.toHaveBeenCalled();
  });

  it("rejects with the reason, offers Undo as Delete does, and sends nothing", async () => {
    const host = mount({ ...prepared, id: "c_j" });
    host.querySelector<HTMLButtonElement>('[data-action="reject-review"]')?.click();
    await flush();
    const reason = host.querySelector<HTMLInputElement>("input[data-review-reason]");
    if (!reason) throw new Error("no reason field");
    reason.value = "Not needed any more";
    reason.dispatchEvent(new InputEvent("input", { bubbles: true }));
    host.querySelector<HTMLButtonElement>('[data-action="confirm-reject"]')?.click();
    await flush();
    expect(fakes.reject).toHaveBeenCalledWith("c_j", "Not needed any more");
    expect(fakes.send).not.toHaveBeenCalled();
    expect(JSON.stringify(toasts.list)).toContain("“Review the fix” rejected");
  });

  it("says a refusal where Send's are, and keeps the question open", async () => {
    const host = mount({ ...prepared, id: "c_k" });
    host.querySelector<HTMLButtonElement>('[data-action="reject-review"]')?.click();
    await flush();
    fakes.reject.mockRejectedValueOnce(new Error("its task was already sent: the review is over"));
    host.querySelector<HTMLButtonElement>('[data-action="confirm-reject"]')?.click();
    await flush();
    expect(host.querySelector("[data-review-error]")?.textContent).toContain("the review is over");
    expect(host.querySelector("[data-review-reject]")).not.toBeNull();
  });
});

describe("the review's pure part", () => {
  it("offers the workspace folder always, its own and the preparer's only when there is one, and the place it has", () => {
    expect(placesOffered("workspace", { own: false, shared: false })).toEqual(["workspace"]);
    expect(placesOffered("workspace", { own: true, shared: true })).toEqual(["workspace", "own", "shared"]);
    expect(placesOffered("shared", { own: false, shared: false })).toEqual(["workspace", "shared"]);
    expect(placesOffered("own", { own: false, shared: true })).toEqual(["workspace", "own", "shared"]);
  });

  it("names a folder of its own, made or not, `own`", () => {
    expect(wirePlace({ kind: "own-pending" })).toBe("own");
    expect(wirePlace({ kind: "workspace" })).toBe("workspace");
    expect(wirePlace({ kind: "shared", folder: { plugin: "git", path: "x", label: "x" } })).toBe("shared");
  });

  it("keeps tags as the server does: lower case, spaces made -, blanks and repeats dropped", () => {
    expect(normalTags([" Crate  X ", "crate-x", "", "Review"])).toEqual(["crate-x", "review"]);
  });
});

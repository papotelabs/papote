// @vitest-environment jsdom
// What a secret conversation looks like (mockups conversations/secret): the New menu's lock item,
// which creates one with `secret: true` and opens it, or says the backend's refusal in a toast; the
// list row's lock badge in the warning tone (a child says so); the header's badge; and the start
// notice drawn as a warning, not as the person's words.

import type { Conversation } from "@bindings/Conversation";
import type { Message } from "@bindings/Message";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

vi.mock("../src/state/preparedPresets", () => ({ usePresets: () => () => [], wandHiddenAt: () => false }));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  usePlugins: () => () => ({ status: "ready", data: { plugins: {} } }),
  workFacts: () => ({ file: null }),
  menuBlocks: () => [],
}));

const { connection } = await import("../src/state/client");
const { toasts } = await import("../src/state/toasts");
const { NewButton } = await import("../src/ui/prepared/NewButton");
const { ShellMenuHost } = await import("../src/ui/plugins/ShellMenu");
const { closeShellMenu } = await import("../src/state/shellMenu");
const { ConversationList } = await import("../src/ui/dock/Dock");
const { Head } = await import("../src/ui/dock/ConversationView");
const { MessageView } = await import("../src/ui/dock/MessageView");
const { SecretNotice } = await import("../src/ui/dock/SecretNotice");
const { isSecretId } = await import("../src/state/secretConversation");

let dispose: (() => void) | undefined;
beforeAll(() => {
  Object.defineProperty(Element.prototype, "scrollIntoView", { configurable: true, value: () => undefined });
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => {
  closeShellMenu();
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  vi.restoreAllMocks();
  for (const t of [...toasts.list]) toasts.dismiss(t.id);
});

function mountButton(workspace: string | null) {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => [createComponent(NewButton, { workspace, onNew: () => undefined }), createComponent(ShellMenuHost, {})], host);
  host.querySelector<HTMLButtonElement>('[data-action="new-from-prepared"]')?.click();
}

describe("the New secret conversation item", () => {
  it("sits under New conversation, with a lock, in the warning tone, and says what it keeps", () => {
    mountButton("dev");
    const items = [...document.querySelectorAll<HTMLElement>('[data-menu-place="new-menu"] [data-menu-item]')];
    expect(items.slice(0, 2).map((i) => i.dataset.menuItem)).toEqual(["shell.new-conversation", "shell.new-secret"]);
    const secret = items[1];
    expect(secret?.textContent).toContain("New secret conversation");
    expect(secret?.textContent).toContain("Kept in memory only, gone at restart.");
    expect(secret?.querySelector('[data-icon="lock"]')).not.toBeNull();
    expect(secret?.classList.contains("text-pending-text")).toBe(true);
  });

  it("creates the conversation with `secret: true` in the workspace and opens it", async () => {
    const request = vi.spyOn(connection, "request").mockResolvedValue({ conversation: { id: "c_new_secret" } });
    mountButton("dev");
    document.querySelector<HTMLElement>('[data-menu-item="shell.new-secret"]')?.click();
    await vi.waitFor(() => { expect(window.location.search).toContain("c=c_new_secret"); });
    expect(request).toHaveBeenCalledWith("conversation.create", { workspace: "dev", secret: true });
    expect(isSecretId("c_new_secret")).toBe(true);
  });

  it("creates it outside any workspace from Home's menu", async () => {
    const request = vi.spyOn(connection, "request").mockResolvedValue({ conversation: { id: "c_home_secret" } });
    mountButton(null);
    document.querySelector<HTMLElement>('#new-home-menu [data-menu-item="shell.new-secret"]')?.click();
    await vi.waitFor(() => { expect(request).toHaveBeenCalledWith("conversation.create", { secret: true }); });
  });

  it("says the backend's refusal as it is, in a toast", async () => {
    vi.spyOn(connection, "request").mockRejectedValue(new Error("Codex cannot run a secret conversation: pick another provider."));
    mountButton("dev");
    document.querySelector<HTMLElement>('[data-menu-item="shell.new-secret"]')?.click();
    await vi.waitFor(() => { expect(toasts.list).toHaveLength(1); });
    const [toast] = toasts.list;
    expect(toast?.kind === "view" && toast.view.text).toBe("The secret conversation could not be started: Codex cannot run a secret conversation: pick another provider.");
    expect(toast?.kind === "view" && toast.view.tone).toBe("danger");
  });
});

const make = (id: string, over: Partial<Conversation> = {}): Conversation => ({
  id, workspace: null, title: `T-${id}`, tags: [], state: "your-turn", agent: "assistant", provider: "demo", model: "demo",
  effort: null, approvalMode: "ask", modelChosen: false, effortChosen: false, costMicros: 0, messageCount: 1, createdAt: 0, updatedAt: 0,
  ...over,
}) as unknown as Conversation;

describe("a secret conversation's row and header", () => {
  it("shows the lock badge on its row, and says a child is one", () => {
    const host = document.createElement("div");
    document.body.append(host);
    const rows = [make("p", { secret: true }), make("k", { secret: true, preparedBy: { conversation: "p", agent: "assistant", sharedFolder: false, started: true } }), make("plain")];
    dispose = render(() => createComponent(ConversationList, {
      list: { status: "ready", error: null, groups: [{ slug: null, name: "Outside", rows }] }, frame: null, label: "Conversations", workspaceName: null, onNew: () => undefined,
    }), host);
    const row = (id: string) => host.querySelector<HTMLElement>(`[role=row][data-key="${id}"] [data-conversation]`);
    expect(row("p")?.hasAttribute("data-secret")).toBe(true);
    expect(row("p")?.querySelector('[data-part="secret-badge"]')?.textContent).toBe("Secret");
    expect(row("p")?.querySelector('[data-part="secret-badge"] [data-tone="warning"] [data-icon="lock"]')).not.toBeNull();
    expect(row("k")?.querySelector('[data-part="secret-badge"]')?.textContent).toBe("Secret · child");
    expect(row("plain")?.hasAttribute("data-secret")).toBe(false);
    expect(row("plain")?.querySelector('[data-part="secret-badge"]')).toBeNull();
  });

  it("shows the badge and the warning tint on its header, and neither on another's", () => {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => [
      createComponent(Head, { title: "Salary", secret: true, onBack: () => undefined }),
      createComponent(Head, { title: "Plain", onBack: () => undefined }),
    ], host);
    const [secret, plain] = [...host.querySelectorAll<HTMLElement>("[data-conversation-head]")];
    expect(secret?.hasAttribute("data-secret")).toBe(true);
    expect(secret?.classList.contains("bg-pending-bg")).toBe(true);
    expect(secret?.querySelector('[data-part="secret-badge"] [data-icon="lock"]')).not.toBeNull();
    expect(plain?.hasAttribute("data-secret")).toBe(false);
    expect(plain?.querySelector('[data-part="secret-badge"]')).toBeNull();
  });
});

describe("the start notice", () => {
  it("is drawn as a warning with the lock, from the backend's own message", () => {
    const text = "[message from another conversation: this conversation is secret]\nKept in memory only: it is lost when Papote restarts.\n[end of message from another conversation]";
    const message = { id: "m_1", conversationId: "c_1", role: "user", status: "complete", blocks: [{ type: "text", text }] } as unknown as Message;
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(MessageView, {
      message, resultOf: () => undefined, turn: {} as never, tools: {} as never, messageOf: () => undefined, prompt: () => undefined, lends: {} as never,
    }), host);
    const bubble = host.querySelector<HTMLElement>('[data-notice-event="secret"]');
    expect(bubble?.classList.contains("bg-pending-bg")).toBe(true);
    expect(bubble?.querySelector('[data-icon="lock"]')).not.toBeNull();
    expect(bubble?.textContent).toContain("This conversation is secret");
    expect(bubble?.textContent).toContain("Kept in memory only: it is lost when Papote restarts.");
    expect(bubble?.textContent).not.toContain("[message from another conversation");
  });

  it("draws its body under the title", () => {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(SecretNotice, { body: "Body text", id: "m_2", ref: () => undefined }), host);
    expect(host.querySelector('[data-message="m_2"]')?.textContent).toContain("Body text");
  });
});

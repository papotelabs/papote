// @vitest-environment jsdom
// A conversation's Copy link, Copy id and Copy link to message (ui/dock/conversationCopy.ts): a copy
// that worked says so in a toast, as the workspace's Copy link does; a refusal keeps copyText's
// error toast alone; an item that names nothing (a message's text) copies quietly.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { toasts } from "../src/state/toasts";
import { conversationCopy, copyOfConversation } from "../src/ui/dock/conversationCopy";

const writeText = vi.fn<(text: string) => Promise<void>>();

beforeEach(() => {
  writeText.mockReset();
  writeText.mockResolvedValue(undefined);
  Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
});
afterEach(() => {
  for (const t of [...toasts.list]) toasts.dismiss(t.id);
  Reflect.deleteProperty(navigator, "clipboard");
});

const shown = () => toasts.list.map((t) => (t.kind === "view" ? `${t.view.tone}: ${t.view.text}` : t.kind));

describe("copyOfConversation", () => {
  it("says the link of the conversation was copied, by its title", async () => {
    await copyOfConversation("http://x/c/c_1", "link", "Fix the build");
    expect(writeText).toHaveBeenCalledWith("http://x/c/c_1");
    expect(shown()).toEqual(["success: Link to Fix the build copied"]);
  });

  it("says the id was copied, with words for a conversation without a title", async () => {
    await copyOfConversation("c_1", "id", "  ");
    expect(shown()).toEqual(["success: Id of Untitled conversation copied"]);
  });

  it("says a message's link was copied", async () => {
    await copyOfConversation("http://x/c/c_1#m_9", "messageLink", "");
    expect(shown()).toEqual(["success: Link to the message copied"]);
  });

  it("keeps one toast when another copy follows", async () => {
    await copyOfConversation("http://x/c/c_1", "link", "A");
    await copyOfConversation("c_1", "id", "A");
    expect(shown()).toEqual(["success: Id of A copied"]);
  });

  it("says a refusal as an error only", async () => {
    writeText.mockRejectedValue(new Error("the clipboard refused it"));
    await copyOfConversation("c_1", "id", "A");
    expect(shown()).toHaveLength(1);
    expect(shown()[0]).toMatch(/^danger: .*the clipboard refused it/);
  });
});

describe("conversationCopy", () => {
  it("copies an unnamed text quietly, and says a named one with the title of the moment", async () => {
    let title = "Before";
    const copy = conversationCopy(() => title);
    copy("some text of a message");
    title = "After";
    copy("http://x/c/c_1", "link");
    await vi.waitFor(() => { expect(shown()).toEqual(["success: Link to After copied"]); });
    expect(writeText.mock.calls).toEqual([["some text of a message"], ["http://x/c/c_1"]]);
  });
});

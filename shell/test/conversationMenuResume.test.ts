// @vitest-environment jsdom
// The Resume item of an open conversation's menus (ui/dock/ConversationMenu.tsx), shown only for an
// interrupted conversation: the ⋯ menu's item and the header's right-click menu both ask
// `resumeConversation` for the conversation's id, and a refusal is shown through `onError`.

import type { Conversation } from "@bindings/Conversation";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { MenuAction, MenuEntry, MenuFacts } from "../src/ui/lib/contextMenu";

const resume = vi.hoisted(() => vi.fn<(id: string) => Promise<void>>());
vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  resumeConversation: resume,
}));

const { ConversationMenu } = await import("../src/ui/dock/ConversationMenu");
const { SEPARATOR, isSubmenu, providerOf } = await import("../src/ui/lib/contextMenu");

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; resume.mockReset(); });

const flush = async () => { for (let i = 0; i < 3; i++) await new Promise((r) => setTimeout(r, 0)); };

const conversation = (state: string) => ({
  id: "c_1", workspace: "dev", state, provider: "demo", model: "default", tags: [], title: "T",
}) as unknown as Conversation;

async function open(state: string, onError: (m: string | null) => void = () => undefined, head?: HTMLElement, frame: string | null = "dev") {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(ConversationMenu, { conversation: conversation(state), frame, full: false, onBack: () => undefined, onError, head }), host);
  host.querySelector<HTMLElement>('[data-action="conversation-menu"]')?.click();
  await flush();
}
const item = () => document.querySelector<HTMLElement>('[data-action="resume"]');
/** The two entries drawn after Resume: a line, or an item by its action. */
const kindsAfterResume = () => {
  const drawn = [...document.querySelectorAll("hr, [data-action]")].map((e) => (e.tagName === "HR" ? "line" : e.getAttribute("data-action")));
  return drawn.slice(drawn.indexOf("resume") + 1).slice(0, 2);
};

describe("the ⋯ menu's Resume item", () => {
  it("is shown for an interrupted conversation, and asks to resume it by id", async () => {
    resume.mockResolvedValue(undefined);
    const onError = vi.fn();
    await open("interrupted", onError);
    expect(item()?.textContent).toMatch(/resume/i);
    item()?.click();
    expect(resume).toHaveBeenCalledExactlyOnceWith("c_1");
    expect(onError).toHaveBeenCalledWith(null);
  });

  it("has one line under it, with or without an item that leads somewhere", async () => {
    await open("interrupted");
    expect(kindsAfterResume()).toEqual(["line", "rename"]);
    dispose?.();
    document.body.innerHTML = "";
    await open("interrupted", undefined, undefined, null);
    expect(kindsAfterResume()).toEqual(["line", "open-full-view"]);
  });

  it("is absent for any other state", async () => {
    await open("needs-you");
    expect(item()).toBeNull();
    expect(document.querySelector('[data-action="rename"]')).not.toBeNull();
  });

  it("shows the refusal as other menu items do", async () => {
    resume.mockRejectedValue(new Error("no card to answer"));
    const onError = vi.fn();
    await open("interrupted", onError);
    item()?.click();
    await vi.waitFor(() => { expect(onError).toHaveBeenLastCalledWith("no card to answer"); });
  });
});

describe("the header's right-click menu", () => {
  const idOf = (e: MenuEntry | undefined) => (e === undefined || e === SEPARATOR || isSubmenu(e) ? null : e.id);
  const entriesOf = (head: HTMLElement) => providerOf(head)?.({} as MenuFacts) ?? [];

  it("leads with Resume for an interrupted conversation, which asks to resume it", async () => {
    resume.mockResolvedValue(undefined);
    const head = document.createElement("div");
    await open("interrupted", () => undefined, head);
    const entries = entriesOf(head);
    expect(idOf(entries[0])).toBe("resume");
    // One line, then the next group: nothing leads somewhere here.
    expect(entries[1]).toBe(SEPARATOR);
    expect(idOf(entries[2])).toBe("rename");
    (entries[0] as MenuAction).run();
    expect(resume).toHaveBeenCalledExactlyOnceWith("c_1");
  });

  it("shows its refusal through onError", async () => {
    resume.mockRejectedValue(new Error("refused"));
    const onError = vi.fn();
    const head = document.createElement("div");
    await open("interrupted", onError, head);
    (entriesOf(head)[0] as MenuAction).run();
    await vi.waitFor(() => { expect(onError).toHaveBeenLastCalledWith("refused"); });
  });

  it("has no Resume for another state", async () => {
    const head = document.createElement("div");
    await open("your-turn", () => undefined, head);
    expect(entriesOf(head).map(idOf)).not.toContain("resume");
  });
});

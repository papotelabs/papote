// @vitest-environment jsdom
// The composer's End (Composer.tsx, ComposerEnd.tsx) on a conversation whose worktree's plugin
// declares end actions (QA: End beside Send ended it at once, nothing said of its worktree): as in
// the ⋯ menu, End offers those actions, each opening the end dialog, but for one that ends at once
// (`immediate`), which runs with End showing it works. A conversation with no folder keeps its plain End.

import type { Conversation } from "@bindings/Conversation";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

const READY = {
  status: "ready", error: null, errorCode: null,
  data: { plugins: { git: { added: {}, workingFolder: [{ end: [{ id: "merge", title: "End and merge", icon: "git-merge" }, { id: "discard", title: "End and discard", danger: true, immediate: true }] }] } } },
};
const fakes = vi.hoisted(() => {
  const plugins: unknown = {};
  return { setState: vi.fn(() => Promise.resolve()), plugins };
});

vi.mock("../src/state/conversationStateUndo", () => ({ setStateWithUndo: fakes.setState }));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: () => () => fakes.plugins,
}));
vi.mock("../src/state/endSafety", () => ({ probeEndSafety: () => undefined, shownEnd: (_c: string, a: unknown) => a }));

const { Composer } = await import("../src/ui/dock/Composer");
const { endRequest, closeEnd } = await import("../src/state/conversationEnd");

const base = {
  id: "c1", workspace: "w", title: "QA tree one", tags: [], state: "your-turn", agent: "papote.assistant", provider: "demo", model: "demo",
  effort: null, approvalMode: "ask", modelChosen: false, effortChosen: false, costMicros: 0, messageCount: 1, createdAt: 0, updatedAt: 0,
};
const inWorktree = { ...base, workingFolder: { plugin: "git", path: ".papote/work/hello", label: "papote/hello" }, ownWorkingFolder: true } as unknown as Conversation;

beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
let dispose: (() => void) | undefined;
beforeEach(() => { fakes.plugins = READY; });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; closeEnd(); fakes.setState.mockClear(); });

function mount(conversation: Conversation): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(Composer, { conversation }), host);
  return host;
}

describe("the composer's End", () => {
  it("offers a worktree's end actions rather than ending it at once", async () => {
    const host = mount(inWorktree);
    expect(host.querySelector('[data-action="state-ended"]')).toBeNull();
    const button = host.querySelector<HTMLButtonElement>('[data-action="end-choices"]');
    // It says it opens a menu, and whether the menu is open.
    expect(button?.getAttribute("aria-haspopup")).toBe("menu");
    expect(button?.getAttribute("aria-expanded")).toBe("false");
    button?.click();
    await vi.waitFor(() => { expect(document.querySelector('[role="menu"]')).not.toBeNull(); });
    expect(button?.getAttribute("aria-expanded")).toBe("true");
    const items = [...document.querySelectorAll<HTMLElement>('[role="menu"] [role="menuitem"]')];
    expect(items.map((i) => i.getAttribute("data-action"))).toEqual(["end-merge", "end-discard"]);
    items[0]?.click();
    expect(endRequest()).toMatchObject({ conversation: "c1", action: { id: "merge" }, card: null });
    expect(fakes.setState).not.toHaveBeenCalled();
  });

  it("ends at once for an action that says so, End showing it works until the answer", async () => {
    const { connection } = await import("../src/state/client");
    let answer: (v: unknown) => void = () => undefined;
    const request = vi.spyOn(connection, "request").mockImplementation(() => new Promise((resolve) => { answer = resolve; }));
    const host = mount(inWorktree);
    const button = host.querySelector<HTMLButtonElement>('[data-action="end-choices"]');
    button?.click();
    await vi.waitFor(() => { expect(document.querySelector('[data-action="end-discard"]')).not.toBeNull(); });
    const item = document.querySelector<HTMLElement>('[data-action="end-discard"]');
    expect(item?.textContent).toBe("End and discard");
    expect(item?.hasAttribute("aria-haspopup")).toBe(false);
    item?.click();
    expect(request.mock.calls.filter(([m]) => m.startsWith("conversation."))).toEqual([["conversation.end", { conversation: "c1", action: "discard" }]]);
    expect(endRequest()).toBeNull();
    expect(button?.textContent).toBe("Ending…");
    expect(button?.disabled).toBe(true);
    expect(button?.getAttribute("aria-busy")).toBe("true");
    answer({ conversation: { id: "c1" } });
    await vi.waitFor(() => { expect(button?.textContent).toBe("End"); });
    expect(button?.disabled).toBe(false);
    request.mockRestore();
  });

  it("holds End while the folder's plugins load, nothing ended meanwhile", () => {
    fakes.plugins = { status: "loading", error: null, errorCode: null, data: undefined };
    const host = mount(inWorktree);
    expect(host.querySelector('[data-action="end-choices"]')).toBeNull();
    const end = host.querySelector<HTMLButtonElement>('[data-action="state-ended"]');
    expect(end?.disabled).toBe(true);
    end?.click();
    expect(fakes.setState).not.toHaveBeenCalled();
  });

  it("offers the plain End once the folder's plugins failed to load, as the ⋯ menu does", () => {
    fakes.plugins = { status: "error", error: "offline", errorCode: null, data: undefined };
    const host = mount(inWorktree);
    const end = host.querySelector<HTMLButtonElement>('[data-action="state-ended"]');
    expect(end?.disabled).toBe(false);
    end?.click();
    expect(fakes.setState).toHaveBeenCalledWith(expect.objectContaining({ id: "c1" }), "ended");
  });

  it("keeps a plain End for a conversation with no folder of its own", () => {
    const host = mount(base as unknown as Conversation);
    expect(host.querySelector('[data-action="end-choices"]')).toBeNull();
    host.querySelector<HTMLButtonElement>('[data-action="state-ended"]')?.click();
    expect(fakes.setState).toHaveBeenCalledWith(expect.objectContaining({ id: "c1" }), "ended");
  });
});

// @vitest-environment jsdom
// The Ctrl K palette under a list that changes (ui/keys/Palette.tsx, state/palette.ts): a
// conversation's activity does not reorder the rows shown, and the highlighted row stays on its
// item, so Enter opens the one highlighted; a new query starts again at the first row; a row gone
// gives the highlight to the default; and "Nothing matches" waits while the conversations' or the
// workspaces' list is still loading, saying "Searching…" meanwhile.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const h = await vi.hoisted(async () => {
  const { createSignal } = await import("solid-js");
  const [conversations, setConversations] = createSignal<Record<string, unknown>>({});
  const [topic, setTopic] = createSignal<"loading" | "ready" | "error">("ready");
  const [spaces, setSpaces] = createSignal<"loading" | "ready" | "error">("ready");
  return { conversations, setConversations, topic, setTopic, spaces, setSpaces, navigated: [] as string[] };
});
vi.mock("../src/state/client", async (importOriginal) => ({
  // Connected (paletteMocks.ts), with the lists of this test.
  ...(await import("./paletteMocks")).clientMock(await importOriginal<typeof import("../src/state/client")>()),
  workspaces: { get status() { return h.spaces(); }, error: null, list: [] },
  useTopic: () => () => ({ status: h.topic(), error: null, errorCode: null, data: h.topic() === "ready" ? { conversations: h.conversations() } : undefined }),
}));
vi.mock("../src/state/router", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/router")>()),
  navigate: (to: string) => { h.navigated.push(to); },
}));

const { setKeyPlace } = await import("../src/state/keymap");
const { SETTLE_MS, closePalette, openPalette } = await import("../src/state/palette");
const { Palette } = await import("../src/ui/keys/Palette");

const conv = (id: string, title: string, updatedAt: number) => ({ id, title, workspace: null, state: "done", updatedAt });

let dispose: (() => void) | undefined;
beforeAll(() => {
  Element.prototype.scrollIntoView = () => undefined;
  HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
  HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
});
afterEach(() => {
  closePalette();
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  h.navigated.length = 0;
  h.setTopic("ready");
  h.setSpaces("ready");
  vi.useRealTimers();
});

function opened() {
  setKeyPlace({ workspace: null, commands: [], providers: [] });
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(Palette, {}), host);
  openPalette();
  const input = host.querySelector<HTMLInputElement>('[role="combobox"]') as HTMLInputElement;
  const type = (text: string) => { input.value = text; input.dispatchEvent(new InputEvent("input", { bubbles: true })); };
  const key = (k: string) => { input.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true })); };
  const chosen = () => document.getElementById(input.getAttribute("aria-activedescendant") ?? "")?.dataset.row;
  const rows = () => Array.from(host.querySelectorAll<HTMLElement>('[role="option"]'), (r) => r.dataset.row);
  const note = () => host.querySelector("[data-note=nothing]")?.textContent ?? null;
  const foot = () => host.querySelector("[data-part=foot]")?.textContent ?? "";
  return { type, key, chosen, rows, note, foot };
}

describe("the palette's highlighted row", () => {
  it("stays on its conversation, kept in its place while the list reorders, and Enter opens that one", () => {
    h.setConversations({ c_1: conv("c_1", "Bench notes", 10), c_2: conv("c_2", "Bench plan", 20) });
    const p = opened();
    p.type("bench");
    expect(p.rows()).toEqual(["conversations:c_2", "conversations:c_1"]);
    expect(p.chosen()).toBe("conversations:c_2");
    // The other conversation was just active: the rows shown keep their place, and the highlight its item.
    h.setConversations({ c_1: conv("c_1", "Bench notes", 30), c_2: conv("c_2", "Bench plan", 20) });
    expect(p.rows()).toEqual(["conversations:c_2", "conversations:c_1"]);
    expect(p.chosen()).toBe("conversations:c_2");
    p.key("Enter");
    expect(h.navigated).toEqual(["/?c=c_2"]);
  });

  it("goes back to the first row when the query changes, or to the default once its row is gone", () => {
    h.setConversations({ c_1: conv("c_1", "Bench notes", 10), c_2: conv("c_2", "Bench plan", 20) });
    const p = opened();
    p.type("bench");
    h.setConversations({ c_1: conv("c_1", "Bench notes", 30), c_2: conv("c_2", "Bench plan", 20) });
    expect(p.chosen()).toBe("conversations:c_2");
    p.type("benc");
    expect(p.rows()).toEqual(["conversations:c_1", "conversations:c_2"]);
    expect(p.chosen()).toBe("conversations:c_1");
    p.key("ArrowDown");
    expect(p.chosen()).toBe("conversations:c_2");
    h.setConversations({ c_1: conv("c_1", "Bench notes", 30), c_2: null });
    expect(p.rows()).toEqual(["conversations:c_1"]);
    expect(p.chosen()).toBe("conversations:c_1");
  });
});

describe("the palette while the names load", () => {
  it("says Searching…, not Nothing matches, until the conversations' list is read or failed", () => {
    h.setConversations({});
    h.setTopic("loading");
    const p = opened();
    p.type("zzz");
    expect(p.note()).toBeNull();
    expect(p.foot()).toContain("Searching…");
    h.setTopic("error");
    expect(p.foot()).not.toContain("Searching…");
    // dev said "Nothing matches" here; the list was never read, so the conversations were not
    // searched: their results are said missing, and "Searched …" no longer names them. Try again
    // could not read the list again (the topic retries itself), so none is offered.
    const missing = document.querySelector("[data-note=missing][data-kind=conversations]");
    expect(missing?.textContent).toContain("Conversations could not search");
    expect(missing?.querySelector("[data-action=retry]")).toBeNull();
    expect(p.note()).toContain("Nothing matches “zzz”.");
    expect(p.note()).not.toContain("Conversations");
    expect(p.foot()).toContain("without Conversations");
  });

  it("says the workspaces are missing when their list failed to load, not that none matches", () => {
    h.setSpaces("error");
    const p = opened();
    p.type("zzz");
    const missing = document.querySelector("[data-note=missing][data-kind=workspaces]");
    expect(missing?.textContent).toContain("Workspaces could not search");
    expect(missing?.querySelector("[data-action=retry]")).toBeNull();
    expect(p.note()).not.toContain("Workspaces");
  });

  it("waits for the workspaces' list too, and only for a query, at most the settle time", async () => {
    vi.useFakeTimers();
    h.setSpaces("loading");
    const p = opened();
    expect(p.foot()).not.toContain("Searching…");
    p.type("zzz");
    expect(p.note()).toBeNull();
    h.setSpaces("ready");
    expect(p.note()).toContain("Nothing matches “zzz”.");
    h.setSpaces("loading");
    p.type("yyy");
    await vi.advanceTimersByTimeAsync(SETTLE_MS);
    // Shown after the settle time, still saying it searches: not "Nothing matches" yet.
    expect(p.note()).toBeNull();
    expect(p.foot()).toContain("Searching…");
  });
});

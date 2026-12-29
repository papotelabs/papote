// @vitest-environment jsdom
// A long conversation opens with its newest messages drawn and the older ones mounted after, in
// idle chunks; Go to the top and a link to an old message mount them all at once.

import type { Conversation } from "@bindings/Conversation";
import type { ConversationSnapshot } from "@bindings/ConversationSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const fakes = vi.hoisted(() => ({ snapshot: undefined as ConversationSnapshot | undefined }));

vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  useConversation: () => () => ({ status: "ready", error: null, errorCode: null, data: fakes.snapshot }),
}));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: { plugins: { dashboard: { name: "Dashboard", menus: [] } } } }),
}));

const { ConversationView } = await import("../src/ui/dock/ConversationView");
const { navigate } = await import("../src/state/router");

const COUNT = 60;
const FIRST_SHOWN = 12;
const STARTED = new Date(2026, 11, 13, 7, 30).getTime();
const idOf = (i: number): string => `m_${String(i + 1).padStart(3, "0")}`;

function snapshotOfMessages(): ConversationSnapshot {
  const conversation = {
    id: "c_long", workspace: "dev", title: "Long", tags: [], state: "done", agent: "assistant", provider: "demo", model: "demo",
    effort: null, approvalMode: "important-only", modelChosen: false, effortChosen: false, costMicros: 0, messageCount: COUNT,
    createdAt: STARTED, updatedAt: STARTED + COUNT * 1000,
  } as unknown as Conversation;
  const messages = Object.fromEntries(Array.from({ length: COUNT }, (_, i) => [idOf(i), {
    conversationId: "c_long", turnId: "r_01", status: "complete", id: idOf(i), role: "user", createdAt: STARTED + i * 1000,
    blocks: [{ type: "text", text: `Message ${i + 1}` }],
  }]));
  return { conversation, messages, cards: {}, turns: {}, feedback: {} } as unknown as ConversationSnapshot;
}

let dispose: (() => void) | undefined;
let host: HTMLElement;

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal("requestIdleCallback", undefined);
  vi.stubGlobal("ResizeObserver", class { observe() { /* nothing to measure */ } disconnect() { /* nothing held */ } });
  Element.prototype.scrollIntoView = () => undefined;
  Element.prototype.scrollTo = () => undefined;
  fakes.snapshot = snapshotOfMessages();
  host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(ConversationView, { id: "c_long", frame: null, full: false }), host);
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  navigate("/");
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const drawn = (): string[] => Array.from(host.querySelectorAll("[data-message]"), (el) => el.getAttribute("data-message") ?? "");
const allIds = Array.from({ length: COUNT }, (_, i) => idOf(i));

describe("a long conversation, opened", () => {
  it("draws only its newest messages at first", () => {
    expect(drawn()).toEqual(allIds.slice(COUNT - FIRST_SHOWN));
    expect(drawn().at(-1)).toBe(idOf(COUNT - 1));
  });

  it("mounts the older ones in order as the browser is idle", () => {
    vi.runAllTimers();
    expect(drawn()).toEqual(allIds);
  });

  it("mounts them all at once on Go to the top", () => {
    host.querySelector<HTMLElement>('[data-action="to-top"]')?.click();
    expect(drawn()).toEqual(allIds);
  });

  it.each(["wheel", "touchstart", "pointerdown", "keydown"])("mounts them all at once on a %s in the messages, before the scroll applies", (type) => {
    const region = host.querySelector<HTMLElement>('[role="region"][aria-label="Messages"]');
    expect(region).not.toBeNull();
    region?.dispatchEvent(new Event(type, { bubbles: true, cancelable: true }));
    expect(drawn()).toEqual(allIds);
  });

  it("mounts the first message for a link to it", () => {
    navigate(`/c/c_long#${idOf(0)}`);
    expect(drawn()).toEqual(allIds);
    expect(document.getElementById(idOf(0))).not.toBeNull();
  });
});

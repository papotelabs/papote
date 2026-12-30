// @vitest-environment jsdom
// A press on a card in the consent layer reaches the connection once plugin code has run: the
// recorder (api/trustedInput.ts) sees a press inside the layer's closed root as one on its host, so
// the host is a press zone. A script's press there, a press outside every zone and one in a
// plugin's page view still send nothing (wiki: Plugin sandbox › The line).

import type { Card } from "@bindings/Card";
import type { ConversationSnapshot } from "@bindings/ConversationSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

const hoisted = vi.hoisted(() => {
  window.history.replaceState(null, "", "/?c=c1");
  const snapshot: { value: unknown } = { value: undefined };
  return { snapshot };
});
const answerCard = vi.hoisted(() => vi.fn<(id: string, answer: unknown) => Promise<void>>(() => Promise.resolve()));
vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  answerCard,
  useConversation: () => () => ({ status: "ready", error: null, errorCode: null, data: hoisted.snapshot.value }),
}));

import { Connection } from "../src/api/connection";
import { codes } from "../src/api/rpc";
import { inPressZone, personPressedFor, trustEventsForTests } from "../src/api/trustedInput";
import { pageViewMounted, resetPluginCodeRanForTests } from "../src/state/pageViews";
import { ConsentLayer } from "../src/ui/consent/ConsentLayer";
import type { PressDeps } from "../src/ui/consent/consentGuard";
import { guardZonePresses } from "../src/ui/lib/trustedPress";
import { FakeSocket, settle } from "./fakes";

const persons = new WeakSet<Event>();
const ANSWER = { card: "k_01", answer: { kind: "confirmation", choice: "confirm", pick: "always-allow" } };

let dispose: (() => void) | undefined;
let release: (() => void) | undefined;
let guard: AbortController | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
beforeEach(() => { trustEventsForTests((e) => persons.has(e)); });
afterEach(() => {
  guard?.abort();
  dispose?.();
  release?.();
  dispose = release = guard = undefined;
  trustEventsForTests(null);
  resetPluginCodeRanForTests();
  document.body.innerHTML = "";
  answerCard.mockClear();
});

function card(): Card {
  return {
    id: "k_01", conversationId: "c1", owner: "papote", toolCallId: null, turnId: "t", createdAt: 0, settledAt: null,
    kind: "confirmation", status: "pending",
    data: { source: "agent", action: "Delete the build folder", details: "", why: "hard-to-undo" },
    outcome: null, fallback: "Confirm: Delete the build folder",
  } as unknown as Card;
}

/** The layer with a waiting card, a page view mounted, and the app's guard on the zones. */
function mount(): { root: ShadowRoot; host: HTMLElement; button: HTMLButtonElement } {
  release = pageViewMounted();
  guard = new AbortController();
  guardZonePresses(guard.signal);
  const snapshot: unknown = {
    conversation: { id: "c1", workspace: null, agent: "assistant", title: "Test" },
    messages: {}, cards: { k_01: card() }, turns: {},
  } satisfies Partial<Record<keyof ConversationSnapshot, unknown>>;
  hoisted.snapshot.value = snapshot;
  const seen: { root?: ShadowRoot } = {};
  const box = document.createElement("div");
  document.body.append(box);
  // A DOM without layout: the layer's own checks of the point are answered as a real press would.
  const deps: Partial<PressDeps> = {
    trusted: (e) => persons.has(e),
    visible: () => true,
    rootHit: () => { const b = seen.root?.querySelector('[data-action="confirm"]'); return b ? [b] : []; },
    pageHit: () => { const h = document.querySelector("[data-papote-consent]"); return h ? [h] : []; },
  };
  dispose = render(() => createComponent(ConsentLayer, { guard: deps, probe: (r: ShadowRoot) => { seen.root = r; } }), box);
  const root = seen.root;
  const host = document.querySelector<HTMLElement>("[data-papote-consent]");
  const button = root?.querySelector<HTMLButtonElement>('[data-action="confirm"]');
  if (!root || !host || !button) throw new Error("the consent layer drew no card");
  return { root, host, button };
}

/** An event the browser dispatches for the person (`isTrusted`). */
function personal<E extends Event>(e: E): E {
  persons.add(e);
  return e;
}

async function connected(): Promise<{ connection: Connection; socket: FakeSocket }> {
  let socket: FakeSocket | null = null;
  const connection = new Connection({
    getLaunch: () => Promise.resolve({ url: "ws://127.0.0.1:4100", token: "ab".repeat(32) }),
    openSocket: (url, protocols) => { socket = new FakeSocket(url, protocols); return socket; },
    setTimer: () => 0,
    clearTimer: () => undefined,
  });
  connection.start();
  await settle();
  const s = socket as FakeSocket | null;
  if (s === null) throw new Error("no socket");
  s.open();
  await settle();
  s.reply(s.lastRequest().id, { api: 1, server: "0.1.0" });
  await settle();
  return { connection, socket: s };
}

const answered = (socket: FakeSocket) => socket.sent.some((m) => (m as { method?: string }).method === "card.answer");

describe("a card's press in the consent layer", () => {
  it("counts as the person's press in a zone, and the connection sends the answer", async () => {
    const { connection, socket } = await connected();
    const { host, button } = mount();
    expect(personPressedFor({ kind: "zone" })).toBe(false);
    button.dispatchEvent(personal(new MouseEvent("click", { bubbles: true, composed: true, cancelable: true, detail: 1 })));
    await settle();
    // The layer's own guard took the press, and the card answered.
    expect(answerCard).toHaveBeenCalledWith("k_01", { kind: "confirmation", choice: "confirm" });
    // The window saw it on the host: the host is the zone.
    connection.request("card.answer", ANSWER as never).catch(() => undefined);
    expect(answered(socket)).toBe(true);
    expect(personPressedFor({ kind: "zone" })).toBe(true);
    expect(inPressZone(host)).toBe(true);
  });

  it("counts a key pressed on the card's button (Enter or Space)", () => {
    const { button } = mount();
    button.dispatchEvent(personal(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, composed: true })));
    expect(personPressedFor({ kind: "zone" })).toBe(true);
  });

  it("drops a script's click on the card's button: nothing answered, nothing sent", async () => {
    const { connection, socket } = await connected();
    const { button } = mount();
    const click = new MouseEvent("click", { bubbles: true, composed: true, cancelable: true, detail: 1 });
    button.dispatchEvent(click);
    await settle();
    expect(click.defaultPrevented).toBe(true);
    expect(answerCard).not.toHaveBeenCalled();
    await expect(connection.request("card.answer", ANSWER as never)).rejects.toMatchObject({ code: codes.noPress });
    expect(answered(socket)).toBe(false);
  });

  it("sends nothing after a press outside every zone, or in a plugin's page view", async () => {
    const { connection, socket } = await connected();
    mount();
    const bare = document.createElement("button");
    const view = document.createElement("section");
    view.dataset.viewRuntime = "page";
    view.dataset.plugin = "json-editor";
    const inView = document.createElement("button");
    view.append(inView);
    document.body.append(bare, view);
    for (const el of [bare, inView]) {
      el.dispatchEvent(personal(new MouseEvent("click", { bubbles: true, composed: true })));
      await expect(connection.request("card.answer", ANSWER as never)).rejects.toMatchObject({ code: codes.noPress });
    }
    expect(answered(socket)).toBe(false);
  });
});

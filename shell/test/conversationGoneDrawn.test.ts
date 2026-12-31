// @vitest-environment jsdom
// A conversation view that had loaded, then is told the conversation was deleted: the server sends
// a patch notice that skips a seq, the topic subscribes again and the `sub` fails with not found.
// The view then draws the not-found state, with no messages and no composer. The real topics run
// here, over a fake transport; only the hook that hands a view its topic is the test's.

import type { Conversation } from "@bindings/Conversation";
import type { ConversationSnapshot } from "@bindings/ConversationSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { codes } from "../src/api/rpc";
import { Topics } from "../src/api/topics";
import { FakeTransport } from "./fakes";

const h = vi.hoisted(() => ({ topics: undefined as unknown as { acquire: (topic: string) => { state: unknown } } }));

vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  useConversation: (id: () => string | null) => {
    const handle = h.topics.acquire(`conversation/${id() ?? ""}`);
    return () => handle.state;
  },
}));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: { plugins: {} } }),
}));

const { ConversationView } = await import("../src/ui/dock/ConversationView");

const ID = "c_deleted";
const TOPIC = `conversation/${ID}`;
const AT = new Date(2026, 11, 13, 7, 30).getTime();

const header = {
  id: ID, workspace: "dev", title: "Doomed", tags: [], state: "your-turn", agent: "assistant", provider: "demo", model: "demo",
  effort: null, approvalMode: "important-only", modelChosen: false, effortChosen: false, costMicros: 0, messageCount: 1,
  createdAt: AT, updatedAt: AT,
} as unknown as Conversation;

const snapshot = {
  conversation: header,
  messages: { m_01: { conversationId: ID, turnId: "r_01", status: "complete", id: "m_01", role: "user", createdAt: AT, blocks: [{ type: "text", text: "Hello there" }] } },
  cards: {},
  turns: {},
  feedback: {},
} as unknown as ConversationSnapshot;

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  Element.prototype.scrollIntoView = () => undefined;
  Element.prototype.scrollTo = () => undefined;
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

/** Opens the view on a transport whose first `sub` has been answered: loaded, ready. */
async function openLoaded(full: boolean): Promise<{ host: HTMLElement; transport: FakeTransport; topics: Topics }> {
  const transport = new FakeTransport();
  const topics = new Topics(transport, (fn) => { fn(); });
  h.topics = topics;
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(ConversationView, { id: ID, frame: null, full }), host);
  transport.of("sub")[0]?.resolve({ topic: TOPIC, seq: 1, snapshot });
  await vi.waitFor(() => { expect(host.querySelector("[data-message]")).not.toBeNull(); });
  return { host, transport, topics };
}

describe.each([[false, "in the panel"], [true, "full page"]])("a conversation view told it was deleted (%s: %s)", (full) => {
  it("draws the not-found state, with no messages and no composer, once its resubscription is not found", async () => {
    const { host, transport, topics } = await openLoaded(full);
    expect(host.querySelector('[data-action="send"]')).not.toBeNull();
    expect(host.querySelector('[data-empty="not-found-conversation"]')).toBeNull();

    // The notice skips a seq (1 → 3): a gap, so the topic subscribes again.
    transport.push({ topic: TOPIC, seq: 3, ops: [] });
    await vi.waitFor(() => { expect(transport.of("sub")).toHaveLength(2); });
    expect(topics.resubscribes).toBe(1);
    transport.failLast("sub", codes.notFound, "no such conversation");

    await vi.waitFor(() => { expect(host.querySelector('[data-empty="not-found-conversation"]')).not.toBeNull(); });
    const state = host.querySelector('[data-empty="not-found-conversation"]');
    expect(state?.getAttribute("role")).toBe("status");
    expect(state?.querySelector("h1, h2, h3")?.textContent).toBe("This conversation does not exist");
    expect(state?.querySelector("p")?.textContent).toBe("It may have been deleted, or the address is mistyped.");
    expect(host.querySelector("[data-message]")).toBeNull();
    expect(host.querySelector('[data-action="send"]')).toBeNull();
    expect(host.querySelector("textarea")).toBeNull();
    expect(host.textContent).not.toContain("Hello there");
    expect(host.querySelector("[data-view-error]")).toBeNull();
  });
});

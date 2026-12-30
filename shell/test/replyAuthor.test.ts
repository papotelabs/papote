// @vitest-environment jsdom
// Each reply names its own author (state/replyAuthor.ts, ui/dock/turnView.ts), never the
// conversation's current agent: its recorded `agent`, else what the record proves (a nested run's
// called agent, another reply of a turn never handed over), else a neutral "Agent". A handoff
// inside one turn shows the name again where the author changes.

import type { Conversation } from "@bindings/Conversation";
import type { ConversationSnapshot } from "@bindings/ConversationSnapshot";
import { createComponent, createRoot } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { authorHeads, cardAuthors, replyAuthors, type AuthorMessage } from "../src/state/replyAuthor";

const fakes = vi.hoisted((): { snapshot: unknown } => ({ snapshot: undefined }));

vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  useConversation: () => () => ({ status: "ready", error: null, errorCode: null, data: fakes.snapshot }),
}));

const { ConversationView } = await import("../src/ui/dock/ConversationView");
const { createTurnView } = await import("../src/ui/dock/turnView");

const reply = (id: string, turnId: string, agent?: string): AuthorMessage => ({ id, turnId, role: "assistant", ...(agent ? { agent } : {}) });
const person = (id: string, turnId: string): AuthorMessage => ({ id, turnId, role: "user" });

describe("replyAuthors", () => {
  it("takes a reply's own agent first", () => {
    const authors = replyAuthors([person("m_1", "r_1"), reply("m_2", "r_1", "writer")], { r_1: { handedFrom: ["boss"] } });
    expect([...authors]).toEqual([["m_2", "writer"]]);
  });

  it("proves an old reply by its nested run's called agent, or a sibling, only in a turn never handed over", () => {
    const ordered = [reply("m_1", "r_1"), reply("m_2", "r_1", "writer"), reply("m_3", "r_2"), reply("m_4", "r_3"), reply("m_5", "r_3", "tester"), reply("m_6", "r_4")];
    const turns = {
      r_1: {},
      r_2: { parent: { turn: "r_1", toolCall: "t_1", agent: "mockups.designer" } },
      r_3: { handedFrom: ["writer"] },
    };
    const authors = replyAuthors(ordered, turns);
    expect(authors.get("m_1")).toBe("writer");
    expect(authors.get("m_3")).toBe("mockups.designer");
    // Handed over: the other reply proves nothing; no record at all: nothing either.
    expect(authors.get("m_4")).toBeNull();
    expect(authors.get("m_6")).toBeNull();
  });

  it("names nobody in a handed-over nested run", () => {
    const turns = { r_2: { parent: { turn: "r_1", toolCall: "t_1", agent: "designer" }, handedFrom: ["designer"] } };
    expect(replyAuthors([reply("m_1", "r_2")], turns).get("m_1")).toBeNull();
  });
});

describe("authorHeads", () => {
  it("heads each turn, and again where the author changes inside it", () => {
    const ordered = [person("m_0", "r_1"), reply("m_1", "r_1"), reply("m_2", "r_1"), reply("m_3", "r_1"), reply("m_4", "r_2")];
    const authors = new Map<string, string | null>([["m_1", "writer"], ["m_2", "writer"], ["m_3", "tester"], ["m_4", null]]);
    expect([...authorHeads(ordered, authors)]).toEqual(["m_1", "m_3", "m_4"]);
  });

  it("heads an unknown author after a known one", () => {
    const authors = new Map<string, string | null>([["m_1", "writer"], ["m_2", null]]);
    expect([...authorHeads([reply("m_1", "r_1"), reply("m_2", "r_1")], authors)]).toEqual(["m_1", "m_2"]);
  });
});

describe("cardAuthors", () => {
  it("names the author of the last reply of the card's turn before it, else its nested run's agent", () => {
    const messages = { m_1: reply("m_1", "r_1"), m_2: reply("m_2", "r_1"), m_3: person("m_3", "r_1") };
    const authors = new Map<string, string | null>([["m_1", "writer"], ["m_2", "tester"]]);
    const cards = { k_1: { id: "k_1", turnId: "r_1" }, k_2: { id: "k_2", turnId: "r_1" }, k_3: { id: "k_3", turnId: "r_2" }, k_4: { id: "k_4", turnId: "r_3" } };
    const turns = { r_1: {}, r_2: { parent: { turn: "r_1", toolCall: "t", agent: "designer" } }, r_3: { handedFrom: ["x"] } };
    const items = ["k_1", "m:m_1", "k:k_1", "m:m_2", "m:m_3", "k:k_2", "k:k_3", "k:k_4", "k:gone", "m:gone"];
    const out = cardAuthors(items, messages, cards, authors, turns);
    expect([...out]).toEqual([["k_1", "writer"], ["k_2", "tester"], ["k_3", "designer"], ["k_4", null]]);
  });
});

const header = {
  id: "c_1", workspace: null, title: "Authors", tags: [], state: "done", agent: "reviewer", provider: "demo", model: "demo",
  effort: null, approvalMode: "important-only", modelChosen: false, effortChosen: false, costMicros: 0, messageCount: 8,
  createdAt: 0, updatedAt: 0,
} as unknown as Conversation;

function snapshot(): ConversationSnapshot {
  const text = (t: string) => ({ type: "text", text: t });
  const call = (id: string) => ({ type: "toolCall", id, name: "files.read", input: {} });
  const m = (id: string, turnId: string, role: string, agent?: string, blocks: unknown[] = [text(id)]) =>
    ({ id, conversationId: header.id, turnId, role, status: "complete", createdAt: Number(id.slice(2)), blocks, ...(agent ? { agent } : {}) });
  const turn = (id: string, extra: object) =>
    ({ id, conversationId: header.id, status: "completed", steps: 1, stepAllowance: 50, costMicros: 0, costAllowanceMicros: 1, interrupted: false, startedAt: 0, ...extra });
  return {
    conversation: header,
    messages: {
      m_01: m("m_01", "r_1", "user"),
      m_02: m("m_02", "r_1", "assistant", "writer"),
      m_03: m("m_03", "r_1", "assistant"),
      m_04: m("m_04", "r_2", "user"),
      // The tester's reply only calls a tool: it would fold into the writer's group, but its author changed.
      m_05: m("m_05", "r_2", "assistant", "writer", [text("m_05"), call("t_1")]),
      m_06: m("m_06", "r_2", "assistant", "tester", [call("t_2")]),
      m_07: m("m_07", "r_3", "user"),
      m_08: m("m_08", "r_3", "assistant"),
    },
    cards: {},
    turns: { r_1: turn("r_1", {}), r_2: turn("r_2", { handedFrom: ["writer"] }), r_3: turn("r_3", { handedFrom: ["writer"] }) },
    feedback: {},
  } as unknown as ConversationSnapshot;
}

describe("a card's asker", () => {
  it("is its turn's proven author, else the current agent while it waits, else a neutral name", () => {
    const base = snapshot();
    const card = (id: string, turnId: string, status: string) => ({ id, turnId, status, kind: "confirmation", owner: "papote" });
    const withCards = { ...base, cards: { k_1: card("k_1", "r_1", "answered"), k_2: card("k_2", "r_9", "answered"), k_3: card("k_3", "r_9", "pending") } } as unknown as ConversationSnapshot;
    const items = ["m:m_01", "m:m_02", "k:k_1", "k:k_2", "k:k_3"];
    createRoot((done) => {
      const { cardAsker } = createTurnView(() => withCards, () => items, () => true);
      expect(cardAsker("k_1", false)).toBe("Writer");
      expect(cardAsker("k_2", false)).toBe("the agent");
      expect(cardAsker("k_3", true)).toBe("Reviewer");
      done();
    });
  });
});

let dispose: (() => void) | undefined;
let host: HTMLElement;

beforeEach(() => {
  vi.stubGlobal("ResizeObserver", class { observe() { /* nothing to measure */ } disconnect() { /* nothing held */ } });
  Element.prototype.scrollIntoView = () => undefined;
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; vi.unstubAllGlobals(); });

describe("a conversation's name lines", () => {
  it("name each reply's author, again at a handoff, and a neutral name where nothing proves one", () => {
    fakes.snapshot = snapshot();
    host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(ConversationView, { id: header.id, frame: null, full: false }), host);
    const head = (id: string) => host.querySelector(`[data-message="${id}"] [data-turn-head]`)?.textContent ?? null;
    expect(head("m_02")).toContain("Writer");
    // Same turn, same author: no second name line, but its screen-reader name is the author's.
    expect(head("m_03")).toBeNull();
    expect(host.querySelector('[data-message="m_03"] .sr-only')?.textContent).toBe("Writer:");
    expect(head("m_05")).toContain("Writer");
    expect(head("m_06")).toContain("Tester");
    expect(head("m_08")).toContain("Agent");
    expect(host.querySelector("[data-turn-head]")?.closest("[data-message]")?.getAttribute("data-message")).toBe("m_02");
    expect(host.textContent).not.toContain("Reviewer ·");
  });
});

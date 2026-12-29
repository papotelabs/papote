// @vitest-environment jsdom
// A hidden automated run opened in the panel (wiki: Automated notes, "Conversation links"): it is
// read from `conversation/<id>` alone, and drawn read only under its banner: no composer, no
// Stop, no ⋯ menu, no chip to choose an agent from; its tool calls and results as usual. Another
// conversation keeps all of them.

import type { Conversation } from "@bindings/Conversation";
import type { ConversationSnapshot } from "@bindings/ConversationSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { runBanner, runDate, runNoteTitle } from "../src/state/automatedRun";

const fakes = vi.hoisted(() => {
  const state: { asked: (string | null)[]; snapshot: unknown } = { asked: [], snapshot: undefined };
  return state;
});

vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  // The topic the view reads: `conversation/<id>`, whatever lists hold (or do not hold) the id.
  useConversation: (id: () => string | null) => () => {
    fakes.asked.push(id());
    return { status: "ready", error: null, errorCode: null, data: fakes.snapshot };
  },
}));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: { plugins: { dashboard: { name: "Dashboard", menus: [] } } } }),
}));

const { ConversationView } = await import("../src/ui/dock/ConversationView");

const STARTED = new Date(2026, 11, 13, 7, 30).getTime();

const header = {
  id: "c_run", workspace: "dev", title: "Markets · 13 Dec 07:30", tags: [], state: "done", agent: "assistant", provider: "demo", model: "demo",
  effort: null, approvalMode: "important-only", modelChosen: false, effortChosen: false, costMicros: 1200, messageCount: 3,
  createdAt: STARTED, updatedAt: STARTED + 60_000,
} as unknown as Conversation;

function snapshotOf(conversation: Conversation): ConversationSnapshot {
  const base = { conversationId: conversation.id, turnId: "r_01", status: "complete" };
  return {
    conversation,
    messages: {
      m_01: { ...base, id: "m_01", role: "user", createdAt: STARTED, blocks: [{ type: "text", text: "Summarise the markets." }] },
      m_02: {
        ...base, id: "m_02", role: "assistant", createdAt: STARTED + 1000,
        blocks: [{ type: "toolCall", id: "t_1", name: "files.read", input: { path: "notes/markets.md" } }, { type: "text", text: "Stocks rose. See [[conversation:c_run]]." }],
      },
      m_03: { ...base, id: "m_03", role: "tool", createdAt: STARTED + 2000, blocks: [{ type: "toolResult", toolCallId: "t_1", content: "the file's text", isError: false }] },
    },
    cards: {},
    turns: { r_01: { id: "r_01", conversationId: conversation.id, status: "completed", steps: 2, stepAllowance: 50, costMicros: 1200, costAllowanceMicros: 1_000_000, interrupted: false, startedAt: STARTED, endedAt: STARTED + 60_000, unattended: true } },
    feedback: {},
  } as unknown as ConversationSnapshot;
}

let dispose: (() => void) | undefined;
let host: HTMLElement;

beforeEach(() => {
  fakes.asked.length = 0;
  // jsdom has neither: the transcript follows its end with one and scrolls with the other.
  vi.stubGlobal("ResizeObserver", class { observe() { /* nothing to measure */ } disconnect() { /* nothing held */ } });
  Element.prototype.scrollIntoView = () => undefined;
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; vi.unstubAllGlobals(); });

function open(conversation: Conversation): void {
  fakes.snapshot = snapshotOf(conversation);
  host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(ConversationView, { id: conversation.id, frame: null, full: false }), host);
}

describe("the words of a run's banner", () => {
  it("takes the note's title from the run's title, before its time", () => {
    expect(runNoteTitle("Markets · 13 Dec 07:30")).toBe("Markets");
    // A note's own title may hold the separator: only the last part is the time.
    expect(runNoteTitle("Markets · Europe · 13 Dec 07:30")).toBe("Markets · Europe");
    expect(runNoteTitle("Markets")).toBe("Markets");
    expect(runNoteTitle("")).toBe("Untitled conversation");
  });

  it("says the note, the plugin and when it started", () => {
    expect(runDate(STARTED, "en-GB")).toBe("13 Dec 07:30");
    expect(runBanner({ title: "Markets · 13 Dec 07:30", createdAt: STARTED }, "Dashboard", "en-GB")).toBe("Automated run of the note Markets on Dashboard, 13 Dec 07:30");
  });
});

describe("a hidden automated run, opened", () => {
  const run = { ...header, automation: { plugin: "dashboard", key: "p_markets" } } as Conversation;

  it("is read from its own topic and drawn under its banner", () => {
    open(run);
    expect(fakes.asked).toContain("c_run");
    const banner = host.querySelector("[data-automated-run]");
    expect(banner?.getAttribute("role")).toBe("note");
    expect(banner?.getAttribute("data-automated-run")).toBe("dashboard");
    expect(banner?.textContent).toBe(`Automated run of the note Markets on Dashboard, ${runDate(STARTED)}`);
    expect(host.querySelector("h2")?.textContent).toBe("Markets · 13 Dec 07:30");
  });

  it("has no composer, no Stop, no menu and no agent chip", () => {
    open(run);
    expect(host.querySelector("[data-composer]")).toBeNull();
    expect(host.querySelector("textarea")).toBeNull();
    expect(host.querySelector('[data-action="send"]')).toBeNull();
    expect(host.querySelector('[data-action="conversation-menu"]')).toBeNull();
    expect(host.querySelector('[data-action="agent-chip"]')).toBeNull();
    expect(host.querySelector('[data-action^="state-"]')).toBeNull();
    // What it ran on is still said, and its state shown.
    expect(host.querySelector("[data-run-agent]")?.textContent).toBe("Assistant · demo");
    expect(host.querySelector("[data-conversation-head] [data-state]")?.getAttribute("data-state")).toBe("done");
    // Back to the list stays: leaving it is how it closes.
    expect(host.querySelector('[data-action="back-to-list"]')).not.toBeNull();
  });

  it("offers no Stop while it still runs, where another conversation does", () => {
    open({ ...run, state: "working" });
    expect(host.querySelector("[data-conversation-head] [data-state]")?.getAttribute("data-state")).toBe("working");
    expect(host.querySelector('[data-action="stop-turn"]')).toBeNull();
    expect(host.querySelector("textarea")).toBeNull();
    dispose?.();
    open({ ...header, state: "working" });
    expect(host.querySelector('[data-action="stop-turn"]')).not.toBeNull();
  });

  it("draws the turn's messages, its tool call and its links as usual", () => {
    open(run);
    const text = host.querySelector('[aria-label="Messages"]')?.textContent ?? "";
    expect(text).toContain("Summarise the markets.");
    expect(text).toContain("Stocks rose.");
    expect(text).toContain("Files · read");
    expect(host.querySelector('a[data-link-state="conversation"]')?.getAttribute("href")).toBe("/c/c_run");
  });
});

describe("any other conversation", () => {
  it("keeps its composer, its menu and its chip, and has no banner", () => {
    open(header);
    expect(host.querySelector("[data-automated-run]")).toBeNull();
    expect(host.querySelector("textarea")).not.toBeNull();
    expect(host.querySelector('[data-action="conversation-menu"]')).not.toBeNull();
    expect(host.querySelector('[data-action="agent-chip"]')).not.toBeNull();
    expect(host.querySelector("[data-run-agent]")).toBeNull();
  });
});

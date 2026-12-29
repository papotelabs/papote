// @vitest-environment jsdom
// The `link-mcp` card (wiki: External MCP servers › The card `link-mcp`; mockup mcp-links/card.html):
// its flow (the draft it sends, Link testing first, the local address's tick, OAuth linked untested,
// refusals by field or on the card, a locked store) and the card drawn (pending, local address,
// after a Test, settled).

import type { Card } from "@bindings/Card";
import type { CardAnswer } from "@bindings/CardAnswer";
import type { DraftTest } from "@bindings/DraftTest";
import type { LinkDraft } from "@bindings/LinkDraft";
import type { LinkMcpData } from "@bindings/LinkMcpData";
import type { LinkTool } from "@bindings/LinkTool";
import { createComponent, createRoot, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { cardDraft, createLinkCard, errorKeyOf, linkMcpOutcomeOf, type LinkCardDeps } from "../src/state/linkMcpCard";

const answerCard = vi.hoisted(() => vi.fn<(id: string, answer: unknown) => Promise<void>>(() => Promise.resolve()));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), answerCard }));

import { CardView } from "../src/ui/cards/CardView";

const failure = (code: number, message: string, data?: unknown) => new RpcFailure({ code, message, data });

function data(over: Partial<LinkMcpData> = {}): LinkMcpData {
  return {
    id: "linear",
    name: "Linear",
    url: "https://mcp.linear.app/mcp",
    host: "mcp.linear.app",
    auth: "bearer",
    reason: "To file the runner crash.",
    local: null,
    tools: [{ name: "search_issues", description: "Search issues." }, { name: "create_issue" }],
    existing: false,
    ...over,
  };
}

function tool(name: string): LinkTool {
  return { serverName: name, name, title: null, description: `${name} does it`, inputSchema: {}, hints: {}, hash: "h", approved: false, on: false, size: "medium" } as LinkTool;
}

const connected: DraftTest = {
  outcome: "connected",
  protocol: { era: "modern", version: "2026-07-28" },
  serverName: "Linear",
  instructions: null,
  tools: [tool("search_issues"), tool("create_issue")],
  faults: [],
};

function deps(over: Partial<LinkCardDeps> = {}) {
  const sent: CardAnswer[] = [];
  const tested: LinkDraft[] = [];
  const d: LinkCardDeps = {
    test: (draft) => { tested.push(draft); return Promise.resolve(connected); },
    answer: (a) => { sent.push(a); return Promise.resolve(); },
    locked: () => false,
    messageOf: (e) => (e instanceof Error ? e.message : String(e)),
    ...over,
  };
  return { d, sent, tested };
}

function flow(d: LinkCardDeps, shown: LinkMcpData = data()) {
  return createRoot(() => createLinkCard(() => shown, d));
}

describe("the link-mcp card's flow", () => {
  it("reads its own outcome and not an add-plugin's", () => {
    expect(linkMcpOutcomeOf({ decision: "linked", reason: null, tools: ["linear.a"] })?.decision).toBe("linked");
    expect(linkMcpOutcomeOf({ decision: "added", reason: null, alsoAdded: [] } as never)).toBeNull();
    expect(linkMcpOutcomeOf(null)).toBeNull();
  });

  it("drafts the card's address with the person's sign-in, the secret only for a kind that takes one", () => {
    const f = flow(deps().d);
    expect(cardDraft(data(), f.state, "tok")).toEqual({ id: "linear", name: "Linear", url: "https://mcp.linear.app/mcp", auth: "bearer", secret: "tok" });
    f.setAuth("none");
    expect(cardDraft(data(), f.state, "tok")).toEqual({ id: "linear", name: "Linear", url: "https://mcp.linear.app/mcp", auth: "none" });
  });

  it("puts a -32602 by its field, an unconfirmed address by the tick, the rest on the card", () => {
    expect(errorKeyOf(failure(codes.invalidParams, "a custom header needs its name"))).toBe("headerName");
    expect(errorKeyOf(failure(codes.invalidParams, "127.0.0.1 needs the person's confirmation (localConfirmed)"))).toBe("local");
    expect(errorKeyOf(failure(codes.conflict, "mcp.linear.app did not answer"))).toBe("form");
    expect(errorKeyOf(failure(codes.invalidParams, "the header name must be a valid HTTP header name"))).toBe("headerName");
  });

  it("puts a named field: localAddress by the tick, id, name and tools on the card", () => {
    const named = (field: string) => failure(codes.invalidParams, "the name must be 1 to 60 characters", { field });
    expect(errorKeyOf(named("localAddress"))).toBe("local");
    expect(errorKeyOf(named("headerName"))).toBe("headerName");
    expect(errorKeyOf(named("secret"))).toBe("secret");
    expect(errorKeyOf(named("id"))).toBe("form");
    expect(errorKeyOf(named("name"))).toBe("form");
    expect(errorKeyOf(named("tools"))).toBe("form");
  });

  it("Link with no Test tests first, then answers with every tool the Test listed", async () => {
    const { d, sent, tested } = deps();
    const f = flow(d);
    await f.link("tok");
    expect(tested).toHaveLength(1);
    expect(sent).toEqual([{
      kind: "link-mcp",
      choice: "link",
      draft: { id: "linear", name: "Linear", url: "https://mcp.linear.app/mcp", auth: "bearer", secret: "tok" },
      tools: ["search_issues", "create_issue"],
    }]);
  });

  it("Link after a Test sends the tools left ticked, and does not test again", async () => {
    const { d, sent, tested } = deps();
    const f = flow(d);
    await f.test("tok");
    f.tick("create_issue", false);
    await f.link("tok");
    expect(tested).toHaveLength(1);
    expect(sent[0]).toMatchObject({ tools: ["search_issues"] });
  });

  it("does not link when the Test fails, and shows why", async () => {
    const { d, sent } = deps({ test: () => Promise.resolve({ outcome: "failed", reason: "connection refused" }) });
    const f = flow(d);
    await f.link("");
    expect(sent).toHaveLength(0);
    expect(f.state.test).toEqual({ kind: "failed", reason: "connection refused" });
  });

  it("keeps Link off until a local address is ticked, then sends the confirmation", async () => {
    const shown = data({ local: { address: "127.0.0.1", kind: "loopback" } });
    const { d, sent } = deps();
    const f = flow(d, shown);
    expect(f.needsTick()).toBe(true);
    await f.link("tok");
    expect(sent).toHaveLength(0);
    f.confirmLocal(true);
    await f.link("tok");
    expect(sent[0]).toMatchObject({ localConfirmed: true, draft: { localAddress: "127.0.0.1" } });
  });

  it("asks for the address a Test met, unticked", async () => {
    const { d } = deps({ test: () => Promise.resolve({ outcome: "needsConfirmation", local: { address: "10.0.0.4", kind: "private" } }) });
    const f = flow(d);
    await f.test("");
    expect(f.state.asked).toEqual({ address: "10.0.0.4", kind: "private" });
    expect(f.needsTick()).toBe(true);
  });

  it("links an OAuth server with no Test and no tool, to be signed in afterwards", async () => {
    const { d, sent, tested } = deps();
    const f = flow(d, data({ auth: "oauth" }));
    expect(f.testable()).toBe(false);
    await f.test("");
    await f.link("");
    expect(tested).toHaveLength(0);
    expect(sent).toEqual([{ kind: "link-mcp", choice: "link", draft: { id: "linear", name: "Linear", url: "https://mcp.linear.app/mcp", auth: "oauth" }, tools: [] }]);
    expect(f.state.taken).toBe(true);
  });

  it("keeps the card pending with a refusal by its field, and a locked store on the card", async () => {
    const header = deps({ answer: () => Promise.reject(failure(codes.invalidParams, "the header name must be 1 to 64 letters, digits and '-'")) });
    const f = flow(header.d);
    await f.link("tok");
    expect(f.state.errors.headerName).toContain("letters, digits");
    expect(f.state.taken).toBe(false);

    const locked = vi.fn(() => true);
    const store = deps({ answer: () => Promise.reject(failure(codes.conflict, "the secret store is locked", { reason: "locked" })), locked });
    const g = flow(store.d);
    await g.link("tok");
    expect(locked).toHaveBeenCalled();
    expect(g.state.errors.form).toBe("the secret store is locked");
  });

  it("turns an existing link on with the choice alone, and declines with a reason", async () => {
    const { d, sent, tested } = deps();
    await flow(d, data({ existing: true })).link("");
    expect(tested).toHaveLength(0);
    await flow(d).decline("  Use GitHub issues  ");
    expect(sent).toEqual([{ kind: "link-mcp", choice: "link" }, { kind: "link-mcp", choice: "decline", reason: "Use GitHub issues" }]);
  });
});

function linkCard(over: Record<string, unknown> = {}): Card {
  return {
    id: "k1",
    conversationId: "c",
    owner: "papote",
    toolCallId: null,
    turnId: "t",
    createdAt: 0,
    settledAt: null,
    kind: "link-mcp",
    status: "pending",
    data: data(),
    outcome: null,
    fallback: "Proposal to link the MCP server Linear (mcp.linear.app): To file the runner crash.",
    ...over,
  } as unknown as Card;
}

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; answerCard.mockClear(); });

function mount(card: Card): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(CardView, { card, settings: null, workspace: "dev" }), host);
  return host;
}
const button = (host: HTMLElement, action: string) => host.querySelector<HTMLButtonElement>(`[data-action="${action}"]`);

describe("the link-mcp card drawn", () => {
  it("draws the proposal: the address, the agent's claim marked unchecked, Test, Link and Decline", () => {
    const host = mount(linkCard());
    expect(host.textContent).toContain("Link the Linear server to dev?");
    expect(host.textContent).toContain("mcp.linear.app");
    expect(host.textContent).toContain("says it lends 2 tools");
    expect(host.textContent).toContain("not checked: Papote has not contacted the server");
    expect(host.textContent).toContain("Papote contacts the address only when you click Test or Link");
    expect(button(host, "mcp-card-test")?.disabled).toBe(false);
    expect(button(host, "mcp-card-link")?.textContent).toBe("Link");
    expect(host.querySelector('[data-field="mcp-secret"] input, input[data-field="mcp-secret"]')).not.toBeNull();
  });

  it("keeps Link disabled while a local address is unticked", () => {
    const host = mount(linkCard({ data: data({ local: { address: "127.0.0.1", kind: "loopback" } }) }));
    expect(host.textContent).toContain("Connect to 127.0.0.1 on this computer or my network");
    expect(button(host, "mcp-card-link")?.disabled).toBe(true);
  });

  it("asks Turn on here for a link already defined, with no sign-in or Test", () => {
    const host = mount(linkCard({ data: data({ existing: true }) }));
    expect(host.textContent).toContain("Turn on the Linear server in dev?");
    expect(button(host, "mcp-card-link")?.textContent).toBe("Turn on here");
    expect(button(host, "mcp-card-test")).toBeNull();
    expect(host.textContent).not.toContain("not checked");
  });

  it("settles to one line for each outcome", () => {
    const line = (over: Record<string, unknown>) => { const t = mount(linkCard(over)).textContent; dispose?.(); return t; };
    expect(line({ status: "answered", outcome: { decision: "linked", reason: null, tools: ["linear.a", "linear.b", "linear.c"] } })).toContain("Linked Linear (3 tools)");
    expect(line({ status: "declined", outcome: { decision: "declined", reason: "Use GitHub", tools: [] } })).toContain("You declined linking Linear: “Use GitHub”");
    expect(line({ status: "answered", outcome: { decision: "failed", reason: "a plugin is called linear", tools: [] } })).toContain("Linear could not be linked: a plugin is called linear");
    expect(line({ status: "expired" })).toContain("Linear was not linked");
  });

  it("follows a settled card's reason when it changes while drawn", () => {
    const [card, setCard] = createSignal(linkCard({ status: "declined", outcome: { decision: "declined", reason: "Use GitHub", tools: [] } }));
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(CardView, { get card() { return card(); }, settings: null, workspace: "dev" }), host);
    setCard(linkCard({ status: "declined", outcome: { decision: "declined", reason: "Use Jira", tools: [] } }));
    expect(host.textContent).toContain("“Use Jira”");
    setCard(linkCard({ status: "answered", outcome: { decision: "failed", reason: "no network", tools: [] } }));
    setCard(linkCard({ status: "answered", outcome: { decision: "failed", reason: "a plugin is called linear", tools: [] } }));
    expect(host.textContent).toContain("Linear could not be linked: a plugin is called linear");
  });
});

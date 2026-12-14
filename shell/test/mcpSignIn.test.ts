// @vitest-environment jsdom
// The OAuth sign-in of an MCP link (wiki: External MCP servers › OAuth 2.1; mockups
// mcp-links/detail.html, notice.html): the flow (the address opened, an address that cannot be
// opened cancels, a sign-in that ends when the topic shows the link moved on, Cancel, its errors in
// words) and what a conversation's notice offers by the link's status and authentication.

import type { McpLinkView } from "@bindings/McpLinkView";
import type { Card } from "@bindings/Card";
import type { McpLinksSnapshot } from "@bindings/McpLinksSnapshot";
import { createComponent, createRoot, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import type { OpenResult } from "../src/state/external";
import { createSignInFlow, noticeActionOf, signInEnded, type SignInDeps } from "../src/state/mcpSignIn";

const [topicLinks, setTopicLinks] = createSignal<McpLinksSnapshot | undefined>(undefined);
const request = vi.hoisted(() => vi.fn<(method: string, params: unknown) => Promise<unknown>>());
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  return {
    ...real,
    useTopic: (name: () => string | null) => () => (name() === "mcpLinks" ? { data: topicLinks(), error: null, loading: false } : { data: undefined, error: null, loading: false }),
  };
});
vi.mock("../src/state/mcpLinks", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  signInLink: (link: string) => request("mcp.signIn", { link }),
  cancelSignIn: async (link: string) => { await request("mcp.cancelSignIn", { link }); },
}));

import { CardView } from "../src/ui/cards/CardView";

const failure = (code: number, message: string, data?: unknown) => new RpcFailure({ code, message, data });

const view = (over: Partial<McpLinkView> = {}): McpLinkView => ({
  on: ["dev"], secrets: { token: false, header: false, oauth: false }, id: "linear", name: "Linear", url: "https://mcp.linear.app/mcp",
  auth: "oauth", headerName: null, clientId: null, localAddress: null, callTimeoutSeconds: 60, tools: [], faults: [],
  status: { state: "needsSignIn", reason: "this link is not signed in yet" }, checkedAt: null, protocol: null, ...over,
});

const WORDS = { notOauth: "not oauth", notFound: "gone", refused: "not https", openFailed: "no browser", failed: (m: string) => `could not start: ${m}` };

function setup(over: Partial<SignInDeps> = {}) {
  const opened: string[] = [];
  const cancelled: string[] = [];
  const locked = vi.fn(() => false);
  const deps: SignInDeps = {
    signIn: () => Promise.resolve({ address: "https://auth.linear.app/authorize?x=1" }),
    cancel: (link) => { cancelled.push(link); return Promise.resolve(); },
    open: (url): Promise<OpenResult> => { opened.push(url); return Promise.resolve("browser"); },
    locked,
    messageOf: (e) => (e instanceof Error ? e.message : String(e)),
    words: WORDS,
    ...over,
  };
  const flow = createRoot(() => createSignInFlow(deps));
  return { flow, opened, cancelled, locked };
}

describe("the sign-in flow", () => {
  it("opens the address the server answers and waits", async () => {
    const { flow, opened } = setup();
    await flow.start(view(), "Dev");
    expect(opened).toEqual(["https://auth.linear.app/authorize?x=1"]);
    expect(flow.entry("linear").phase).toBe("waiting");
    expect(flow.running("linear")).toBe(true);
    expect(flow.anyRunning()).toBe(true);
  });

  it("cancels the sign-in when the address cannot be opened, and says why", async () => {
    const refused = setup({ open: () => Promise.resolve("refused") });
    await refused.flow.start(view(), "Dev");
    expect(refused.cancelled).toEqual(["linear"]);
    expect(refused.flow.running("linear")).toBe(false);
    expect(refused.flow.entry("linear").error).toBe("not https");

    const failed = setup({ open: () => Promise.resolve("failed") });
    await failed.flow.start(view(), "Dev");
    expect(failed.cancelled).toEqual(["linear"]);
    expect(failed.flow.entry("linear").error).toBe("no browser");
  });

  it("ends when the topic shows the link's status or time of check changed, or the link gone", async () => {
    const { flow } = setup();
    const start = view();
    await flow.start(start, "Dev");
    flow.observe([view()]);
    expect(flow.running("linear")).toBe(true);
    flow.observe([view({ status: { state: "needsSignIn", reason: "the sign-in was cancelled in the browser" }, checkedAt: 1700 })]);
    expect(flow.running("linear")).toBe(false);

    await flow.start(view(), "Dev");
    flow.observe([view({ status: { state: "connected" }, checkedAt: 1800 })]);
    expect(flow.running("linear")).toBe(false);

    await flow.start(view(), "Dev");
    flow.observe([]);
    expect(flow.running("linear")).toBe(false);
    expect(signInEnded({ state: "needsSignIn", checkedAt: null }, view())).toBe(false);
  });

  it("keeps the start as it was, not the live view", async () => {
    const { flow } = setup();
    const live = view();
    await flow.start(live, "Dev");
    live.checkedAt = 5;
    expect(flow.entry("linear").from).toEqual({ state: "needsSignIn", checkedAt: null });
  });

  it("cancels on Cancel, and Cancel with none running sends nothing", async () => {
    const { flow, cancelled } = setup();
    await flow.cancel("linear");
    expect(cancelled).toEqual([]);
    await flow.start(view(), "Dev");
    await flow.cancel("linear");
    expect(cancelled).toEqual(["linear"]);
    expect(flow.running("linear")).toBe(false);
  });

  it("opens nothing when Cancel came while the server answered", async () => {
    let answer: (v: { address: string }) => void = () => undefined;
    const { flow, opened } = setup({ signIn: () => new Promise((r) => { answer = r; }) });
    const started = flow.start(view(), "Dev");
    expect(flow.entry("linear").phase).toBe("starting");
    await flow.cancel("linear");
    answer({ address: "https://auth.linear.app/authorize" });
    await started;
    expect(opened).toEqual([]);
    expect(flow.running("linear")).toBe(false);
  });

  it("says each refusal in words, and a locked store opens the unlock", async () => {
    const said = async (error: Error, locked = false) => {
      const s = setup({ signIn: () => Promise.reject(error) });
      if (locked) s.locked.mockReturnValue(true);
      await s.flow.start(view(), "Dev");
      expect(s.flow.running("linear")).toBe(false);
      return { error: s.flow.entry("linear").error, locked: s.locked };
    };
    expect((await said(failure(codes.notFound, "unknown", { reason: "unknown-mcp-link" }))).error).toBe("gone");
    expect((await said(failure(codes.invalidParams, "not an OAuth link"))).error).toBe("not oauth");
    expect((await said(failure(codes.conflict, "this server needs a client id: ask its owner for one", { reason: "failed" }))).error)
      .toBe("could not start: this server needs a client id: ask its owner for one");
    const locked = await said(failure(codes.conflict, "the secret store is locked", { reason: "locked" }), true);
    expect(locked.locked).toHaveBeenCalledWith(expect.any(RpcFailure), "Dev");
    expect(locked.error).toBe("the secret store is locked");
  });
});

describe("what a notice about a link offers", () => {
  it("reads it from the status and the authentication, never the words", () => {
    expect(noticeActionOf(undefined)).toBeNull();
    expect(noticeActionOf(view())).toBe("signIn");
    expect(noticeActionOf(view({ auth: "bearer" }))).toBe("setToken");
    expect(noticeActionOf(view({ auth: "header", headerName: "X-Key" }))).toBe("setToken");
    expect(noticeActionOf(view({ auth: "none" }))).toBeNull();
    const tool = { serverName: "a", name: "a", title: null, description: "", inputSchema: {}, hints: { readOnly: null, destructive: null, idempotent: null, openWorld: null }, hash: "h", approved: false, on: false, size: "medium" as const };
    expect(noticeActionOf(view({ status: { state: "connected" }, tools: [tool] }))).toBe("review");
    expect(noticeActionOf(view({ status: { state: "connected" }, tools: [{ ...tool, approved: true }] }))).toBeNull();
    expect(noticeActionOf(view({ status: { state: "failing", reason: "timeout" } }))).toBeNull();
  });
});

function notice(mcpLink: string): Card {
  return {
    id: "n1", conversationId: "c", owner: "papote", toolCallId: null, turnId: "t", createdAt: 0, settledAt: null,
    kind: "notification", status: "answered", outcome: null, fallback: "",
    data: { title: "Linear needs you to sign in again; its tools are left out.", mcpLink },
  } as unknown as Card;
}

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; setTopicLinks(undefined); request.mockReset(); });

function mount(card: Card): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(CardView, { card, settings: null, workspace: "dev" }), host);
  return host;
}
const action = (host: HTMLElement, name: string) => host.querySelector<HTMLElement>(`[data-action="${name}"]`);

describe("a notice about a link, drawn", () => {
  it("offers Sign in for an OAuth link that needs it, and shows the waiting line with Cancel", async () => {
    setTopicLinks({ links: [view()] });
    request.mockImplementation((method) => Promise.resolve(method === "mcp.signIn" ? { address: "https://auth.linear.app/authorize" } : {}));
    const open = vi.spyOn(window, "open").mockReturnValue(null);
    const host = mount(notice("linear"));
    const button = action(host, "mcp-sign-in");
    expect(button?.textContent).toBe("Sign in");
    button?.click();
    await vi.waitFor(() => { expect(host.querySelector('[data-mcp-sign-in="waiting"]')).not.toBeNull(); });
    expect(request).toHaveBeenCalledWith("mcp.signIn", { link: "linear" });
    expect(open).toHaveBeenCalledWith("https://auth.linear.app/authorize", "_blank", "noopener,noreferrer");
    expect(host.textContent).toContain("Waiting for the sign-in in your browser");
    action(host, "mcp-sign-in-cancel")?.click();
    await vi.waitFor(() => { expect(request).toHaveBeenCalledWith("mcp.cancelSignIn", { link: "linear" }); });
    expect(host.querySelector("[data-mcp-sign-in]")).toBeNull();
    open.mockRestore();
  });

  it("offers Set token… for a bearer link, Review for a tool held back, nothing for a link not listed", () => {
    setTopicLinks({ links: [view({ auth: "bearer" })] });
    let host = mount(notice("linear"));
    expect(action(host, "mcp-set-token")?.getAttribute("href")).toBe("/settings/experimental/mcp-servers/linear?ws=dev#mcp-edit");
    dispose?.();

    const tool = { serverName: "a", name: "a", title: null, description: "", inputSchema: {}, hints: { readOnly: null, destructive: null, idempotent: null, openWorld: null }, hash: "h", approved: false, on: false, size: "medium" as const };
    setTopicLinks({ links: [view({ status: { state: "connected" }, tools: [tool] })] });
    host = mount(notice("linear"));
    expect(action(host, "mcp-review")?.getAttribute("href")).toBe("/settings/experimental/mcp-servers/linear?ws=dev");
    dispose?.();

    host = mount(notice("other"));
    expect(action(host, "mcp-sign-in")).toBeNull();
    expect(action(host, "mcp-set-token")).toBeNull();
    expect(action(host, "mcp-review")).toBeNull();
  });
});

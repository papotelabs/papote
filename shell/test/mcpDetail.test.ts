// @vitest-environment jsdom
// A link's page (ui/settings/mcp/McpDetail.tsx), drawn: the states of the topic, a link removed
// meanwhile, the head with Test, Sign in and Remove…, the banner each status asks for, the
// connection's facts, Edit, the switch of each workspace and the faults of the last reading.

import type { McpLinkView } from "@bindings/McpLinkView";
import type { McpLinksSnapshot } from "@bindings/McpLinksSnapshot";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent, createRenderEffect, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { TopicState } from "../src/api/topics";

const links = vi.hoisted(() => ({
  checkLink: vi.fn<(link: string) => Promise<void>>(),
  enableLink: vi.fn<(ws: string, link: string, on: boolean) => Promise<void>>(),
}));
vi.mock("../src/state/mcpLinks", async (importOriginal) => ({ ...(await importOriginal<object>()), ...links }));

const known = vi.hoisted(() => ({ list: [] as { slug: string; name: string }[] }));
vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  workspaces: { status: "ready", error: null, get list() { return known.list; } },
}));

const signIn = vi.hoisted(() => ({ start: vi.fn<(link: { id: string }, workspace: string) => void>(), running: new Set<string>() }));
vi.mock("../src/ui/settings/mcp/McpSignIn", () => ({
  startSignIn: signIn.start,
  signIns: { running: (id: string) => signIn.running.has(id) },
  SignInWaiting: () => { const e = document.createElement("i"); e.dataset.part = "waiting"; return e; },
  SignInError: () => { const e = document.createElement("i"); e.dataset.part = "sign-in-error"; return e; },
}));

/** The parts the page hands on to: stubs that show what they were given and how to end them. */
const removal = vi.hoisted(() => { const s: { removed: () => void } = { removed: () => undefined }; return s; });
vi.mock("../src/ui/settings/mcp/McpRemove", () => ({
  secretReference: (id: string) => `link:${id}`,
  McpRemove: (p: { open: boolean; onRemoved?: () => void }) => {
    const e = document.createElement("i");
    e.dataset.part = "remove";
    createRenderEffect(() => { e.dataset.open = String(p.open); });
    removal.removed = () => { p.onRemoved?.(); };
    return e;
  },
}));
const edit = vi.hoisted(() => { const s: { done: () => void } = { done: () => undefined }; return s; });
vi.mock("../src/ui/settings/mcp/McpEdit", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  McpEdit: (p: { onDone: () => void; workspaceName: string }) => {
    const e = document.createElement("i");
    e.dataset.part = "edit";
    e.dataset.workspace = p.workspaceName;
    edit.done = p.onDone;
    return e;
  },
}));
vi.mock("../src/ui/settings/mcp/McpToolRows", () => ({
  McpToolRows: (p: { notSignedIn?: boolean }) => { const e = document.createElement("i"); e.dataset.part = "tools"; e.dataset.notSignedIn = String(p.notSignedIn); return e; },
}));
vi.mock("../src/ui/InvestigateButton", () => ({ InvestigateError: (p: { message: string }) => { const e = document.createElement("i"); e.dataset.investigate = p.message; return e; } }));

import { mcpHref, navigate } from "../src/state/router";
import { McpDetail } from "../src/ui/settings/mcp/McpDetail";
import { authWords } from "../src/ui/settings/mcp/McpParts";
import { formatTime } from "../src/ui/settings/mcp/mcpTime";
import { mcx } from "../src/ui/settings/mcp/mcpStrings";
import { protocolWords } from "../src/ui/settings/mcp/TestOutcome";
import { linkOf, toolOf } from "./mcpFixtures";

const snapshot = { workspace: { slug: "acme", name: "Acme" } } as unknown as WorkspaceSnapshot;
const here = () => location.pathname + location.search + location.hash;

let dispose: (() => void) | undefined;
beforeEach(() => {
  links.checkLink.mockReset().mockResolvedValue(undefined);
  links.enableLink.mockReset().mockResolvedValue(undefined);
  signIn.start.mockReset();
  signIn.running.clear();
  known.list = [{ slug: "acme", name: "Acme" }, { slug: "beta", name: "Beta" }];
  navigate("/settings/mcp/linear?ws=acme", { replace: true });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

/** The page, its topic held in a signal the test can change. */
function page(state: Partial<TopicState<McpLinksSnapshot>> | McpLinkView[] = [linkOf()]) {
  const asState = (s: typeof state): TopicState<McpLinksSnapshot> =>
    Array.isArray(s) ? { status: "ready", error: null, errorCode: null, data: { links: s } } : { status: "loading", error: null, errorCode: null, data: undefined, ...s };
  const [topic, setTopic] = createSignal(asState(state));
  const retry = vi.fn();
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(McpDetail, { link: "linear", topic: { state: topic, retry }, snapshot }), host);
  return { host, retry, set: (s: typeof state) => { setTopic(asState(s)); } };
}
// eslint-disable-next-line @typescript-eslint/no-unnecessary-type-parameters -- the caller names the element it expects
function q<T extends HTMLElement = HTMLElement>(host: ParentNode, sel: string): T {
  const el = host.querySelector(sel);
  if (!(el instanceof HTMLElement)) throw new Error(`missing ${sel}`);
  return el as T;
}
const action = (host: ParentNode, name: string) => host.querySelector<HTMLElement>(`[data-action="${name}"]`);
const fact = (host: ParentNode, name: string) => {
  const dt = [...host.querySelectorAll("dt")].find((e) => e.textContent === name);
  return dt?.nextElementSibling?.textContent ?? null;
};

describe("the states of the topic", () => {
  it("says the list is loading before it is read, with the crumbs naming the link by its id", () => {
    const { host } = page({});
    expect(q(host, "output").textContent).toBe(mcx("list.loading"));
    expect(host.querySelector("h1")).toBeNull();
    expect(q(host, '[data-settings-page="mcp-link"]').dataset.mcpLinkPage).toBe("linear");
    expect(host.textContent).toContain("linear");
  });

  it("says the list failed and reads it again on Retry", () => {
    const { host, retry } = page({ status: "error", error: "socket closed" });
    expect(q(host, '[data-view-error="mcp-links"]').textContent).toContain("socket closed");
    q(host, '[data-action="mcp-retry"]').click();
    expect(retry).toHaveBeenCalledOnce();
  });

  it("says the link is gone, with a way back to the list, when the list holds no such link", () => {
    const { host } = page([linkOf({ id: "other" })]);
    const alert = q(host, '[data-view-error="mcp-link"]');
    expect(alert.textContent).toContain(mcx("detail.missing", { id: "linear" }));
    q(alert, "a").click();
    expect(here()).toBe(mcpHref(null, "acme"));
    expect(host.querySelector("h1")).toBeNull();
  });

  it("shows the page again, then the missing line, as the link comes and goes", () => {
    const { host, set } = page([linkOf()]);
    expect(q(host, "h1").textContent).toBe("Linear");
    set([]);
    expect(host.querySelector("h1")).toBeNull();
    expect(host.querySelector('[data-view-error="mcp-link"]')).not.toBeNull();
  });
});

describe("the head", () => {
  it("shows the name, the address and the status", () => {
    const { host } = page([linkOf({ status: { state: "connected" } })]);
    expect(q(host, "h1").textContent).toBe("Linear");
    expect(host.textContent).toContain("https://mcp.linear.app/mcp");
    expect(host.textContent).toContain("Linear");
  });

  it("checks the link on Test and says Testing… meanwhile, ignoring a second press", async () => {
    let finish: () => void = () => undefined;
    links.checkLink.mockImplementation(() => new Promise<void>((resolve) => { finish = resolve; }));
    const { host } = page();
    q(host, '[data-action="mcp-test"]').click();
    expect(links.checkLink).toHaveBeenCalledWith("linear");
    await vi.waitFor(() => { expect(q(host, '[data-action="mcp-test"]').textContent).toContain(mcx("row.testing")); });
    expect(q(host, '[data-action="mcp-test"]').getAttribute("aria-busy")).toBe("true");
    expect(q<HTMLButtonElement>(host, '[data-action="mcp-remove"]').disabled).toBe(false);
    finish();
    await vi.waitFor(() => { expect(q(host, '[data-action="mcp-test"]').textContent).toContain(mcx("row.test")); });
    expect(links.checkLink).toHaveBeenCalledOnce();
  });

  it("says why a check failed, with an investigation", async () => {
    links.checkLink.mockRejectedValue(new Error("no route"));
    const { host } = page();
    q(host, '[data-action="mcp-test"]').click();
    await vi.waitFor(() => { expect(q(host, '[role="alert"]').textContent).toContain("no route"); });
    expect(q(host, "[data-investigate]").dataset.investigate).toBe("no route");
  });

  it("offers no Sign in for a link that does not use OAuth", () => {
    expect(action(page().host, "mcp-sign-in")).toBeNull();
  });

  it("opens the removal dialog on Remove… and goes back to the list once it is removed", () => {
    const { host } = page();
    expect(q(host, '[data-part="remove"]').dataset.open).toBe("false");
    q(host, '[data-action="mcp-remove"]').click();
    expect(q(host, '[data-part="remove"]').dataset.open).toBe("true");
    removal.removed();
    expect(here()).toBe(mcpHref(null, "acme"));
  });
});

describe("what the status asks of the person", () => {
  it("asks an OAuth link never signed in to sign in, with a banner and the head's button", () => {
    const link = linkOf({ auth: "oauth", status: { state: "needsSignIn", reason: "Sign in" }, checkedAt: null });
    const { host } = page([link]);
    const banner = q(host, '[data-link-reason="not-signed-in"]');
    expect(banner.textContent).toContain(mcx("signIn.notYet"));
    expect(q(host, '[data-action="mcp-sign-in"]').textContent).toBe(mcx("row.signIn"));
    expect(fact(host, mcx("detail.factChecked"))).toBe(mcx("detail.neverSignedIn"));
    q(banner, '[data-action="mcp-sign-in-banner"]').click();
    expect(signIn.start).toHaveBeenCalledWith(link, "Acme");
    q(host, '[data-action="mcp-sign-in"]').click();
    expect(signIn.start).toHaveBeenCalledTimes(2);
  });

  it("gives the reason and Sign in again to an OAuth link whose sign-in ran out", () => {
    const { host } = page([linkOf({ auth: "oauth", status: { state: "needsSignIn", reason: "token expired" }, checkedAt: 1_700_000_000_000 })]);
    const reason = q(host, "[data-link-reason]");
    expect(reason.textContent).toContain("token expired");
    expect(q(reason, '[data-action="mcp-sign-in-banner"]').textContent).toBe(mcx("row.signInAgain"));
    expect(q(host, '[data-action="mcp-sign-in"]').textContent).toBe(mcx("row.signInAgain"));
    expect(fact(host, mcx("detail.factChecked"))).toBe(formatTime(1_700_000_000_000));
  });

  it("gives the reason a link fails, with no sign-in button in it", () => {
    const { host } = page([linkOf({ status: { state: "failing", reason: "timed out" } })]);
    const reason = q(host, "[data-link-reason]");
    expect(reason.textContent).toContain("timed out");
    expect(reason.querySelector("button")).toBeNull();
  });

  it("draws no reason for a connected link", () => {
    expect(page().host.querySelector("[data-link-reason]")).toBeNull();
  });

  it("turns Sign in off and hides the banners while a sign-in runs", () => {
    signIn.running.add("linear");
    const { host } = page([linkOf({ auth: "oauth", status: { state: "needsSignIn", reason: "Sign in" }, checkedAt: null })]);
    expect(q<HTMLButtonElement>(host, '[data-action="mcp-sign-in"]').disabled).toBe(true);
    expect(host.querySelector("[data-link-reason]")).toBeNull();
    expect(host.querySelector('[data-part="waiting"]')).not.toBeNull();
  });

  it("tells the tools list the link is not signed in when it needs a sign-in and has no tool", () => {
    const { host } = page([linkOf({ auth: "oauth", status: { state: "needsSignIn", reason: "x" } })]);
    expect(q(host, '[data-part="tools"]').dataset.notSignedIn).toBe("true");
  });

  it("does not tell it so for a link that has tools", () => {
    const { host } = page([linkOf({ auth: "oauth", status: { state: "needsSignIn", reason: "x" }, tools: [toolOf("a")] })]);
    expect(q(host, '[data-part="tools"]').dataset.notSignedIn).toBe("false");
  });
});

describe("the connection's facts", () => {
  it("lists the id, how it signs in, when it was checked and its call timeout", () => {
    const { host } = page([linkOf({ auth: "header", headerName: "X-Key", callTimeoutSeconds: 45 })]);
    expect(fact(host, mcx("detail.factId"))).toBe("linear");
    expect(fact(host, mcx("detail.factAuth"))).toBe(authWords("header", "X-Key"));
    expect(fact(host, mcx("detail.factChecked"))).toBe(mcx("detail.never"));
    expect(fact(host, mcx("detail.factTimeout"))).toBe(mcx("detail.seconds", { seconds: 45 }));
    expect(fact(host, mcx("detail.factServer"))).toBeNull();
    expect(fact(host, mcx("detail.factLocal"))).toBeNull();
  });

  it("says the secret is saved, not saved, or behind a locked store, by what the link takes", () => {
    const kept = (secrets: McpLinkView["secrets"], auth: McpLinkView["auth"] = "bearer") => fact(page([linkOf({ auth, secrets })]).host, mcx("detail.factKept"));
    expect(kept({ token: true, header: false, oauth: false })).toContain(mcx("detail.secretSet"));
    dispose?.();
    expect(kept({ token: false, header: false, oauth: false })).toContain(mcx("detail.secretUnset"));
    dispose?.();
    expect(kept(null)).toContain(mcx("detail.secretLocked"));
    dispose?.();
    expect(kept({ token: false, header: true, oauth: false }, "header")).toContain(mcx("detail.secretSet"));
    dispose?.();
    expect(kept(null, "none")).toBeNull();
  });

  it("names the server's era and its local address when they are known", () => {
    const protocol = { era: "modern", version: "2026-07-28" } as const;
    const { host } = page([linkOf({ protocol, url: "http://localhost:8080/mcp", localAddress: "localhost:8080" })]);
    expect(fact(host, mcx("detail.factServer"))).toBe(protocolWords(protocol));
    expect(fact(host, mcx("detail.factLocal"))).toContain("localhost:8080");
  });
});

describe("Edit", () => {
  it("opens the form on Edit, hides Edit meanwhile and shows it again when the form is done", () => {
    const { host } = page();
    expect(host.querySelector('[data-part="edit"]')).toBeNull();
    q(host, '[data-action="mcp-edit"]').click();
    expect(q(host, '[data-part="edit"]').dataset.workspace).toBe("Acme");
    expect(action(host, "mcp-edit")).toBeNull();
    edit.done();
    expect(host.querySelector('[data-part="edit"]')).toBeNull();
    expect(action(host, "mcp-edit")).not.toBeNull();
  });

  it("opens the form at once when the address leads to #mcp-edit", () => {
    navigate("/settings/mcp/linear?ws=acme#mcp-edit", { replace: true });
    expect(page().host.querySelector('[data-part="edit"]')).not.toBeNull();
  });
});

describe("the workspaces", () => {
  it("lists every workspace with whether the link is on in it", () => {
    const { host } = page([linkOf({ on: ["beta"] })]);
    const state = (slug: string) => q(host, `[data-workspace="${slug}"]`);
    expect(state("acme").textContent).toContain(mcx("detail.wsOff"));
    expect(state("beta").textContent).toContain(mcx("detail.wsOn"));
    expect(q(state("beta"), '[role="switch"]').getAttribute("aria-checked")).toBe("true");
    expect(q(state("beta"), '[role="switch"]').getAttribute("aria-label")).toBe(mcx("detail.inWs", { name: "Linear", workspace: "Beta" }));
  });

  it("turns the link on in the workspace whose switch is pressed", async () => {
    const { host } = page();
    q(q(host, '[data-workspace="beta"]'), '[role="switch"]').click();
    expect(links.enableLink).toHaveBeenCalledWith("beta", "linear", true);
    await vi.waitFor(() => { expect(q<HTMLButtonElement>(host, '[data-workspace="beta"] [role="switch"]').disabled).toBe(false); });
  });

  it("turns the link off in a workspace it is on in", () => {
    const { host } = page([linkOf({ on: ["acme"] })]);
    q(q(host, '[data-workspace="acme"]'), '[role="switch"]').click();
    expect(links.enableLink).toHaveBeenCalledWith("acme", "linear", false);
  });

  it("turns every switch off while one change is sent", async () => {
    let finish: () => void = () => undefined;
    links.enableLink.mockImplementation(() => new Promise<void>((resolve) => { finish = resolve; }));
    const { host } = page();
    q(q(host, '[data-workspace="beta"]'), '[role="switch"]').click();
    await vi.waitFor(() => { expect(q<HTMLButtonElement>(host, '[data-workspace="acme"] [role="switch"]').disabled).toBe(true); });
    finish();
    await vi.waitFor(() => { expect(q<HTMLButtonElement>(host, '[data-workspace="acme"] [role="switch"]').disabled).toBe(false); });
  });

  it("says why a change failed, naming the workspace of the switch pressed", async () => {
    const { RpcFailure, codes } = await import("../src/api/rpc");
    links.enableLink.mockRejectedValue(new RpcFailure({ code: codes.conflict, message: "clash", data: { reason: "plugin-clash" } }));
    const { host } = page();
    q(q(host, '[data-workspace="beta"]'), '[role="switch"]').click();
    await vi.waitFor(() => { expect(q(host, '[role="alert"]').textContent).toContain(mcx("refusal.clash", { workspace: "Beta" })); });
  });
});

describe("the faults of the last reading", () => {
  it("lists each fault", () => {
    const { host } = page([linkOf({ faults: ["a tool was left out", "a description was cut"] })]);
    const faults = q(host, "[data-link-faults]");
    expect(faults.textContent).toContain(mcx("detail.faults"));
    expect([...faults.querySelectorAll("li")].map((li) => li.textContent)).toEqual(["a tool was left out", "a description was cut"]);
  });

  it("draws nothing when it found none", () => {
    expect(page().host.querySelector("[data-link-faults]")).toBeNull();
  });
});

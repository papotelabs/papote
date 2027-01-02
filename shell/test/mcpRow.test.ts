// @vitest-environment jsdom
// One link in Settings › MCP servers (ui/settings/mcp/McpRow.tsx), drawn: what the row says of the
// link for each status, the action its status asks for, the On switch, Open, the menu, and what is
// sent to `checkLink` and `enableLink` and shown when they fail.

import type { McpLinkView } from "@bindings/McpLinkView";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";

const links = vi.hoisted(() => ({
  checkLink: vi.fn<(link: string) => Promise<void>>(),
  enableLink: vi.fn<(ws: string, link: string, on: boolean) => Promise<void>>(),
}));
vi.mock("../src/state/mcpLinks", async (importOriginal) => ({ ...(await importOriginal<object>()), ...links }));

const signIn = vi.hoisted(() => ({ start: vi.fn<(link: { id: string }, workspace: string) => void>(), running: new Set<string>() }));
vi.mock("../src/ui/settings/mcp/McpSignIn", () => ({
  startSignIn: signIn.start,
  signIns: { running: (id: string) => signIn.running.has(id) },
  SignInWaiting: () => { const e = document.createElement("i"); e.dataset.part = "waiting"; return e; },
  SignInError: () => { const e = document.createElement("i"); e.dataset.part = "sign-in-error"; return e; },
}));
vi.mock("../src/ui/settings/mcp/McpRemove", async () => {
  const { createRenderEffect } = await import("solid-js");
  return {
    McpRemove: (p: { open: boolean }) => {
      const e = document.createElement("i");
      e.dataset.part = "remove";
      createRenderEffect(() => { e.dataset.open = String(p.open); });
      return e;
    },
  };
});
vi.mock("../src/ui/InvestigateButton", () => ({ InvestigateError: (p: { message: string }) => { const e = document.createElement("i"); e.dataset.investigate = p.message; return e; } }));

import { navigate } from "../src/state/router";
import { McpRow, hostLine } from "../src/ui/settings/mcp/McpRow";
import { formatTime } from "../src/ui/settings/mcp/mcpTime";
import { mcx, mcxCount } from "../src/ui/settings/mcp/mcpStrings";
import { linkOf, toolOf } from "./mcpFixtures";

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
beforeEach(() => {
  links.checkLink.mockReset().mockResolvedValue(undefined);
  links.enableLink.mockReset().mockResolvedValue(undefined);
  signIn.start.mockReset();
  signIn.running.clear();
  navigate("/settings/mcp?ws=acme", { replace: true });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function row(link: McpLinkView): HTMLElement {
  const host = document.createElement("ul");
  document.body.append(host);
  dispose = render(() => createComponent(McpRow, { link, workspace: "acme", workspaceName: "Acme" }), host);
  return host;
}
// eslint-disable-next-line @typescript-eslint/no-unnecessary-type-parameters -- the caller names the element it expects
function q<T extends HTMLElement = HTMLElement>(host: ParentNode, sel: string): T {
  const el = host.querySelector(sel);
  if (!(el instanceof HTMLElement)) throw new Error(`missing ${sel}`);
  return el as T;
}
const action = (host: ParentNode, name: string) => host.querySelector<HTMLElement>(`[data-action="${name}"]`);
const here = () => location.pathname + location.search + location.hash;
/** The menu is drawn in a layer of the page, not in the row. */
const menuItem = (name: string) => q(document.body, `[role="menu"] [data-action="${name}"]`);
const openMenu = (host: ParentNode) => { q(host, '[data-action="mcp-menu"]').click(); };

describe("hostLine", () => {
  it("names the host of a public address alone", () => {
    expect(hostLine(linkOf({ url: "https://mcp.linear.app/mcp" }))).toBe("mcp.linear.app");
  });

  it("says a confirmed loopback address is this computer's", () => {
    expect(hostLine(linkOf({ url: "http://localhost:8080/mcp", localAddress: "localhost:8080" }))).toBe(mcx("local.loopback", { host: "localhost:8080" }));
  });

  it("says a confirmed private address is on the network", () => {
    expect(hostLine(linkOf({ url: "http://10.0.0.5:8080/mcp", localAddress: "10.0.0.5:8080" }))).toBe(mcx("local.private", { host: "10.0.0.5:8080" }));
  });
});

describe("what the row says of the link", () => {
  it("shows its name, id, address, host, authentication and tool count", () => {
    const host = row(linkOf({ tools: [toolOf("a"), toolOf("b")] }));
    const li = q(host, '[data-mcp-link="linear"]');
    expect(li.dataset.linkState).toBe("connected");
    expect(li.textContent).toContain("Linear");
    expect(li.textContent).toContain("https://mcp.linear.app/mcp");
    expect(li.textContent).toContain("mcp.linear.app");
    expect(li.textContent).toContain(mcxCount("tools", 2));
  });

  it("says the tools are not offered while the link needs a sign-in, and while it fails", () => {
    const signedOut = row(linkOf({ auth: "oauth", status: { state: "needsSignIn", reason: "Sign in" }, tools: [toolOf("a")] }));
    expect(signedOut.textContent).toContain(mcxCount("tools.notOffered", 1));
    dispose?.();
    const failing = row(linkOf({ status: { state: "failing", reason: "timed out" }, tools: [toolOf("a")] }));
    expect(failing.textContent).toContain(mcxCount("tools.failing", 1));
  });

  it("draws no reason line for a connected or unchecked link", () => {
    expect(row(linkOf()).querySelector("[data-link-reason]")).toBeNull();
    dispose?.();
    expect(row(linkOf({ status: { state: "unchecked" } })).querySelector("[data-link-reason]")).toBeNull();
  });

  it("gives the reason of a failing link that was never checked", () => {
    const host = row(linkOf({ status: { state: "failing", reason: "timed out" }, checkedAt: null }));
    expect(q(host, "[data-link-reason]").textContent).toContain(mcx("row.failingNever", { reason: "timed out" }));
  });

  it("gives the reason and the time of a failing link that was checked", () => {
    const host = row(linkOf({ status: { state: "failing", reason: "timed out" }, checkedAt: 1_700_000_000_000 }));
    expect(q(host, "[data-link-reason]").textContent).toContain(mcx("row.failing", { reason: "timed out", when: formatTime(1_700_000_000_000) }));
  });

  it("gives the reason a link needs a sign-in", () => {
    const host = row(linkOf({ auth: "oauth", status: { state: "needsSignIn", reason: "token expired" } }));
    expect(q(host, "[data-link-reason]").textContent).toContain(mcx("row.needsSignIn", { reason: "token expired" }));
  });

  it("hides the reason while a sign-in runs", () => {
    signIn.running.add("linear");
    const host = row(linkOf({ auth: "oauth", status: { state: "needsSignIn", reason: "token expired" } }));
    expect(host.querySelector("[data-link-reason]")).toBeNull();
    expect(host.querySelector('[data-part="waiting"]')).not.toBeNull();
  });
});

describe("the action the status asks for", () => {
  const signedOut = () => linkOf({ auth: "oauth", status: { state: "needsSignIn", reason: "Sign in" } });

  it("starts the sign-in of an OAuth link, naming the workspace for the unlock prompt", () => {
    const link = signedOut();
    const host = row(link);
    q(host, '[data-action="mcp-sign-in"]').click();
    expect(signIn.start).toHaveBeenCalledWith(link, "Acme");
    expect(action(host, "mcp-set-token")).toBeNull();
  });

  it("turns Sign in off while a sign-in runs", () => {
    signIn.running.add("linear");
    const host = row(signedOut());
    const button = q<HTMLButtonElement>(host, '[data-action="mcp-sign-in"]');
    expect(button.disabled).toBe(true);
    expect(button.getAttribute("aria-busy")).toBe("true");
  });

  it("leads to the edit form on Set token… for a link with a token or a header", () => {
    const host = row(linkOf({ auth: "bearer", status: { state: "needsSignIn", reason: "No token" } }));
    const link = q<HTMLAnchorElement>(host, '[data-action="mcp-set-token"]');
    expect(link.getAttribute("href")).toMatch(/\/linear\?ws=acme#mcp-edit$/);
    link.click();
    expect(here()).toMatch(/\/linear\?ws=acme#mcp-edit$/);
    expect(action(host, "mcp-sign-in")).toBeNull();
  });

  it.each(["failing", "unchecked"] as const)("offers Test for a %s link and checks it", async (state) => {
    const host = row(linkOf({ status: state === "failing" ? { state, reason: "x" } : { state } }));
    q(host, '[data-action="mcp-test"]').click();
    expect(links.checkLink).toHaveBeenCalledWith("linear");
    await vi.waitFor(() => { expect(q<HTMLButtonElement>(host, '[data-action="mcp-test"]').disabled).toBe(false); });
  });

  it("says Testing… and turns the row off while the check runs, and ignores a second press", async () => {
    let finish: () => void = () => undefined;
    links.checkLink.mockImplementation(() => new Promise<void>((resolve) => { finish = resolve; }));
    const host = row(linkOf({ status: { state: "unchecked" } }));
    q(host, '[data-action="mcp-test"]').click();
    await vi.waitFor(() => { expect(q(host, '[data-action="mcp-test"]').textContent).toContain(mcx("row.testing")); });
    expect(q(host, '[data-action="mcp-test"]').getAttribute("aria-busy")).toBe("true");
    expect(q<HTMLButtonElement>(host, '[data-action="mcp-enable"]').disabled).toBe(true);
    q<HTMLButtonElement>(host, '[data-action="mcp-test"]').dispatchEvent(new MouseEvent("click", { bubbles: true }));
    expect(links.checkLink).toHaveBeenCalledOnce();
    finish();
    await vi.waitFor(() => { expect(q(host, '[data-action="mcp-test"]').textContent).toContain(mcx("row.test")); });
  });

  it("offers no action for a connected link", () => {
    const host = row(linkOf());
    for (const name of ["mcp-sign-in", "mcp-set-token", "mcp-test"]) expect(action(host, name)).toBeNull();
  });

  it("says why a check failed, with an investigation", async () => {
    links.checkLink.mockRejectedValue(new Error("no route"));
    const host = row(linkOf({ status: { state: "unchecked" } }));
    q(host, '[data-action="mcp-test"]').click();
    await vi.waitFor(() => { expect(q(host, '[role="alert"]').textContent).toContain("no route"); });
    expect(q(host, "[data-investigate]").dataset.investigate).toBe("no route");
  });
});

describe("the On switch", () => {
  it("is on for a link on in this workspace and off for another", () => {
    expect(q(row(linkOf({ on: ["acme"] })), '[data-action="mcp-enable"]').getAttribute("aria-checked")).toBe("true");
    dispose?.();
    expect(q(row(linkOf({ on: ["other"] })), '[data-action="mcp-enable"]').getAttribute("aria-checked")).toBe("false");
  });

  it("turns the link on in this workspace", async () => {
    const host = row(linkOf());
    q(host, '[data-action="mcp-enable"]').click();
    expect(links.enableLink).toHaveBeenCalledWith("acme", "linear", true);
    await vi.waitFor(() => { expect(q<HTMLButtonElement>(host, '[data-action="mcp-enable"]').disabled).toBe(false); });
  });

  it("turns the link off in this workspace", () => {
    q(row(linkOf({ on: ["acme"] })), '[data-action="mcp-enable"]').click();
    expect(links.enableLink).toHaveBeenCalledWith("acme", "linear", false);
  });

  it("names the clash with a plugin when the server refuses for it", async () => {
    links.enableLink.mockRejectedValue(new RpcFailure({ code: codes.conflict, message: "clash", data: { reason: "plugin-clash" } }));
    const host = row(linkOf());
    q(host, '[data-action="mcp-enable"]').click();
    await vi.waitFor(() => { expect(q(host, '[role="alert"]').textContent).toContain(mcx("refusal.clash", { workspace: "Acme" })); });
  });

  it("shows another failure as it is and forgets a clash once it is switched", async () => {
    links.enableLink.mockRejectedValueOnce(new RpcFailure({ code: codes.conflict, message: "clash", data: { reason: "plugin-clash" } }));
    const host = row(linkOf());
    q(host, '[data-action="mcp-enable"]').click();
    await vi.waitFor(() => { expect(host.querySelector('[role="alert"]')).not.toBeNull(); });
    q(host, '[data-action="mcp-enable"]').click();
    await vi.waitFor(() => { expect(host.querySelector('[role="alert"]')).toBeNull(); });
    expect(links.enableLink).toHaveBeenCalledTimes(2);
  });
});

describe("Open and the menu", () => {
  it("leads to the link's page on Open", () => {
    const host = row(linkOf());
    const open = q<HTMLAnchorElement>(host, '[data-action="mcp-open"]');
    expect(open.getAttribute("href")).toMatch(/\/linear\?ws=acme$/);
    open.click();
    expect(here()).toMatch(/\/linear\?ws=acme$/);
  });

  it("opens the menu on its button and closes it on a second press", () => {
    const host = row(linkOf());
    expect(document.querySelector('[role="menu"]')).toBeNull();
    openMenu(host);
    expect(q(host, '[data-action="mcp-menu"]').getAttribute("aria-expanded")).toBe("true");
    expect(document.querySelector('[role="menu"]')).not.toBeNull();
    openMenu(host);
    expect(document.querySelector('[role="menu"]')).toBeNull();
  });

  it("leads to the edit form on Edit", () => {
    const host = row(linkOf());
    openMenu(host);
    menuItem("mcp-edit").click();
    expect(here()).toMatch(/\/linear\?ws=acme#mcp-edit$/);
    expect(document.querySelector('[role="menu"]')).toBeNull();
  });

  it("checks the link on Test", () => {
    const host = row(linkOf());
    openMenu(host);
    menuItem("mcp-test").click();
    expect(links.checkLink).toHaveBeenCalledWith("linear");
  });

  it("offers Sign in again for an OAuth link only, and starts the sign-in", () => {
    const plain = row(linkOf());
    openMenu(plain);
    expect(document.querySelector('[role="menu"] [data-action="mcp-sign-in"]')).toBeNull();
    dispose?.();
    document.body.innerHTML = "";

    const link = linkOf({ auth: "oauth" });
    const host = row(link);
    openMenu(host);
    menuItem("mcp-sign-in").click();
    expect(signIn.start).toHaveBeenCalledWith(link, "Acme");
  });

  it("opens the removal dialog on Remove…", () => {
    const host = row(linkOf());
    expect(q(host, '[data-part="remove"]').dataset.open).toBe("false");
    openMenu(host);
    menuItem("mcp-remove").click();
    expect(q(host, '[data-part="remove"]').dataset.open).toBe("true");
  });
});

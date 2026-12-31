// @vitest-environment jsdom
// A link's tools on its page (ui/settings/mcp/McpToolRows.tsx), drawn: the empty states, a row per
// tool with its size and On switch, the review of a tool not approved, Approve all, the cost line,
// and what is sent to `setLinkTool` and shown when it fails.

import type { LinkTool } from "@bindings/LinkTool";
import type { McpLinkView } from "@bindings/McpLinkView";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const setLinkTool = vi.hoisted(() => vi.fn<(link: string, tool: string, change: Record<string, unknown>) => Promise<void>>());
vi.mock("../src/state/mcpLinks", async (importOriginal) => ({ ...(await importOriginal<object>()), setLinkTool }));
vi.mock("../src/ui/InvestigateButton", () => ({ InvestigateError: (p: { message: string }) => { const e = document.createElement("i"); e.dataset.investigate = p.message; return e; } }));

import { formatTime } from "../src/ui/settings/mcp/mcpTime";
import { mcx, mcxCount } from "../src/ui/settings/mcp/mcpStrings";
import { McpToolRows } from "../src/ui/settings/mcp/McpToolRows";
import { linkOf, toolOf } from "./mcpFixtures";

let dispose: (() => void) | undefined;
beforeEach(() => { setLinkTool.mockReset().mockResolvedValue(undefined); });
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function open(link: McpLinkView, notSignedIn?: boolean): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(McpToolRows, { link, notSignedIn }), host);
  return host;
}
// eslint-disable-next-line @typescript-eslint/no-unnecessary-type-parameters -- the caller names the element it expects
function q<T extends HTMLElement = HTMLElement>(host: ParentNode, sel: string): T {
  const el = host.querySelector(sel);
  if (!(el instanceof HTMLElement)) throw new Error(`missing ${sel}`);
  return el as T;
}
const tool = (host: ParentNode, name: string) => q(host, `[data-tool="${name}"]`);
const tools = (...list: LinkTool[]) => linkOf({ tools: list });

describe("a link with no tool", () => {
  it("says Test reads them, and draws no list and no cost", () => {
    const host = open(linkOf());
    expect(q(host, "[data-mcp-no-tools]").textContent).toBe(mcx("detail.noTools"));
    expect(q(host, "[data-mcp-no-tools]").dataset.mcpNoTools).toBe("");
    expect(host.querySelector("ul")).toBeNull();
    expect(host.querySelector("[data-mcp-cost]")).toBeNull();
    expect(host.querySelector('[data-action="mcp-approve-all"]')).toBeNull();
  });

  it("says the sign-in reads them for an OAuth link not signed in", () => {
    const host = open(linkOf({ auth: "oauth" }), true);
    expect(q(host, "[data-mcp-no-tools]").dataset.mcpNoTools).toBe("not-signed-in");
    expect(q(host, "[data-mcp-no-tools]").textContent).not.toBe(mcx("detail.noTools"));
  });

  it("shows no reading time before the first check", () => {
    const host = open(linkOf());
    expect(q(host, "h2 + span").textContent).toBe("");
  });
});

describe("the tools of a link", () => {
  it("lists a row per tool as the link offers it, with what the server says of it", () => {
    const host = open(tools(
      toolOf("search", { title: "Search", description: "Finds issues.\nSecond line." }),
      toolOf("make_issue", { serverName: "create-issue" }),
    ));
    expect(tool(host, "search").textContent).toContain("linear.search");
    expect(tool(host, "search").textContent).toContain("Search");
    expect(tool(host, "search").textContent).toContain("Finds issues.");
    expect(tool(host, "search").textContent).not.toContain("Second line.");
    expect(tool(host, "make_issue").textContent).toContain(mcx("tool.serverName", { name: "create-issue" }));
    expect(tool(host, "search").textContent).not.toContain(mcx("tool.serverName", { name: "search" }));
  });

  it("shows the server's hints on a row", () => {
    const host = open(tools(toolOf("search", { hints: { readOnly: true, destructive: null, idempotent: null, openWorld: null } })));
    expect(tool(host, "search").querySelectorAll("[data-tool-hint]")).toHaveLength(1);
  });

  it("shows when the list was read, with the tool count", () => {
    const host = open(linkOf({ tools: [toolOf("a"), toolOf("b")], checkedAt: 1_700_000_000_000 }));
    expect(q(host, "h2 + span").textContent).toBe(mcxCount("detail.toolsMeta", 2, { when: formatTime(1_700_000_000_000) }));
  });

  it("shows the size and the switch each tool has", () => {
    const host = open(tools(toolOf("search", { size: "large", on: false })));
    const row = tool(host, "search");
    expect(q(row, '[data-value="large"]').getAttribute("aria-pressed")).toBe("true");
    expect(q(row, '[data-value="small"]').getAttribute("aria-pressed")).toBe("false");
    expect(q(row, '[role="switch"]').getAttribute("aria-checked")).toBe("false");
  });

  it("shows the tokens the tools that are on add to each turn", () => {
    const host = open(tools(toolOf("a", { description: "x".repeat(400), inputSchema: {} }), toolOf("b", { on: false })));
    expect(q(host, "[data-mcp-cost]").textContent).toContain(mcx("detail.cost", { tokens: 101 }));
  });
});

describe("changing a tool", () => {
  it("sends the new size and keeps the row off while it is sent", async () => {
    let finish: () => void = () => undefined;
    setLinkTool.mockImplementation(() => new Promise<void>((resolve) => { finish = resolve; }));
    const host = open(tools(toolOf("search")));
    q(tool(host, "search"), '[data-value="large"]').click();
    expect(setLinkTool).toHaveBeenCalledWith("linear", "search", { size: "large" });
    await vi.waitFor(() => { expect(q<HTMLButtonElement>(tool(host, "search"), '[role="switch"]').disabled).toBe(true); });
    // A second change while one is sent is ignored.
    q(tool(host, "search"), '[role="switch"]').click();
    expect(setLinkTool).toHaveBeenCalledOnce();
    finish();
    await vi.waitFor(() => { expect(q<HTMLButtonElement>(tool(host, "search"), '[role="switch"]').disabled).toBe(false); });
  });

  it("does not send the size already chosen", () => {
    const host = open(tools(toolOf("search", { size: "small" })));
    q(tool(host, "search"), '[data-value="small"]').click();
    expect(setLinkTool).not.toHaveBeenCalled();
  });

  it("sends the opposite on a press of the switch", () => {
    const host = open(tools(toolOf("search", { on: true })));
    q(tool(host, "search"), '[role="switch"]').click();
    expect(setLinkTool).toHaveBeenCalledWith("linear", "search", { on: false });
  });

  it("says why it failed, with an investigation, and lets the next change be sent", async () => {
    setLinkTool.mockRejectedValueOnce(new Error("link gone"));
    const host = open(tools(toolOf("search")));
    q(tool(host, "search"), '[role="switch"]').click();
    await vi.waitFor(() => { expect(q(host, '[role="alert"]').textContent).toContain("link gone"); });
    expect(q(host, "[data-investigate]").dataset.investigate).toBe("link gone");

    q(tool(host, "search"), '[role="switch"]').click();
    await vi.waitFor(() => { expect(host.querySelector('[role="alert"]')).toBeNull(); });
    expect(setLinkTool).toHaveBeenCalledTimes(2);
  });
});

describe("a tool not approved", () => {
  const fresh = () => tools(toolOf("search", { approved: false, description: "Finds issues.", inputSchema: { type: "object", required: ["q"] } }));

  it("is marked new, with Review, and a tool approved is not", () => {
    const host = open(linkOf({ tools: [toolOf("old"), toolOf("search", { approved: false })] }));
    expect(tool(host, "search").dataset.approved).toBe("false");
    expect(tool(host, "search").textContent).toContain(mcx("tool.new"));
    expect(tool(host, "search").querySelector('[data-action="mcp-tool-review"]')).not.toBeNull();
    expect(tool(host, "old").dataset.approved).toBe("true");
    expect(tool(host, "old").querySelector('[data-action="mcp-tool-review"]')).toBeNull();
  });

  it("opens its whole description and schema on Review, and closes them on Close", () => {
    const host = open(fresh());
    expect(host.querySelector("[data-tool-review]")).toBeNull();
    q(host, '[data-action="mcp-tool-review"]').click();
    const review = q(host, "[data-tool-review]");
    expect(q(host, '[data-action="mcp-tool-review"]').getAttribute("aria-expanded")).toBe("true");
    expect(review.textContent).toContain("Finds issues.");
    expect(q(review, "pre").textContent).toBe(JSON.stringify({ type: "object", required: ["q"] }, null, 2));
    q(review, '[data-action="mcp-tool-review-close"]').click();
    expect(host.querySelector("[data-tool-review]")).toBeNull();
  });

  it("closes the review when Review is pressed again", () => {
    const host = open(fresh());
    q(host, '[data-action="mcp-tool-review"]').click();
    q(host, '[data-action="mcp-tool-review"]').click();
    expect(host.querySelector("[data-tool-review]")).toBeNull();
  });

  it("approves this version of the tool from its review", () => {
    const host = open(fresh());
    q(host, '[data-action="mcp-tool-review"]').click();
    q(host, '[data-action="mcp-tool-approve"]').click();
    expect(setLinkTool).toHaveBeenCalledWith("linear", "search", { approve: true });
  });

  it("approves every tool not yet approved, one after the other, with Approve all", async () => {
    const host = open(linkOf({ tools: [toolOf("a", { approved: false }), toolOf("b"), toolOf("c", { approved: false })] }));
    q(host, '[data-action="mcp-approve-all"]').click();
    await vi.waitFor(() => { expect(setLinkTool).toHaveBeenCalledTimes(2); });
    expect(setLinkTool.mock.calls.map(([, name, change]) => [name, change])).toEqual([["a", { approve: true }], ["c", { approve: true }]]);
  });

  it("stops Approve all at the first failure and says it", async () => {
    setLinkTool.mockRejectedValueOnce(new Error("refused"));
    const host = open(linkOf({ tools: [toolOf("a", { approved: false }), toolOf("c", { approved: false })] }));
    q(host, '[data-action="mcp-approve-all"]').click();
    await vi.waitFor(() => { expect(q(host, '[role="alert"]').textContent).toContain("refused"); });
    expect(setLinkTool).toHaveBeenCalledOnce();
  });

  it("offers no Approve all when every tool is approved", () => {
    expect(open(tools(toolOf("a"))).querySelector('[data-action="mcp-approve-all"]')).toBeNull();
  });
});

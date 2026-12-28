// Settings › MCP servers: its addresses, the rules the page draws from (status, host, cost, the
// draft sent, the field a refusal names) and the add form's flow (Add only after a Test that
// connected with the fields as they are, the local-address confirmation, the tools ticked).

import type { DraftTest } from "@bindings/DraftTest";
import type { LinkDraft } from "@bindings/LinkDraft";
import type { LinkTool } from "@bindings/LinkTool";
import type { McpLinkView } from "@bindings/McpLinkView";
import { describe, expect, it } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { createMcpAddFlow, type AddFlowDeps } from "../src/state/mcpAddFlow";
import {
  EMPTY_FIELDS, costTokens, draftOf, editNeedsSecret, fieldOfInvalid, fieldsOf, invalidFieldOf, firstLine, hostOf, localKindOf, markOf,
  mcpRefusalOf, needsYou, statusTone, suggestId,
} from "../src/state/mcpLinkRules";
import { mcpHref, parseRoute, redirectTarget, settingsRouteHref } from "../src/state/routes";

const tool = (name: string, over: Partial<LinkTool> = {}): LinkTool => ({
  serverName: name, name, title: null, description: "Does a thing.\nMore.", inputSchema: { type: "object" },
  hints: { readOnly: null, destructive: null, idempotent: null, openWorld: null }, hash: "h", approved: true, on: true, size: "medium", ...over,
});
const link = (over: Partial<McpLinkView> = {}): McpLinkView => ({
  on: ["dev"], secrets: { token: true, header: false, oauth: false }, id: "linear", name: "Linear", url: "https://mcp.linear.app/mcp",
  auth: "bearer", headerName: null, clientId: null, localAddress: null, callTimeoutSeconds: 60, tools: [tool("search")], faults: [], status: { state: "connected" },
  checkedAt: null, protocol: null, ...over,
});
const failure = (code: number, message: string, data?: unknown) => new RpcFailure({ code, message, data });

describe("the MCP servers' addresses", () => {
  const at = { name: "settings", category: "experimental", page: "mcp-servers", plugin: null };

  it("reads the list, the add form and a link's page", () => {
    expect(parseRoute("/settings/experimental/mcp-servers")).toEqual(at);
    expect(parseRoute("/settings/experimental/mcp-servers/add")).toEqual({ ...at, mcp: { page: "add" } });
    expect(parseRoute("/settings/experimental/mcp-servers/linear")).toEqual({ ...at, mcp: { page: "link", link: "linear" } });
  });

  it("refuses what is not a link id, and a deeper path", () => {
    expect(parseRoute("/settings/experimental/mcp-servers/Linear").name).toBe("not-found");
    expect(parseRoute("/settings/experimental/mcp-servers/9lives").name).toBe("not-found");
    expect(parseRoute("/settings/experimental/mcp-servers/a%2Fb").name).toBe("not-found");
    expect(parseRoute("/settings/experimental/mcp-servers/linear/tools").name).toBe("not-found");
    // Only MCP servers has pages under it.
    expect(parseRoute("/settings/experimental/features/add").name).toBe("not-found");
  });

  it("writes each with ?ws and reads it back", () => {
    expect(mcpHref(null, "dev")).toBe("/settings/experimental/mcp-servers?ws=dev");
    expect(mcpHref({ page: "add" }, "dev")).toBe("/settings/experimental/mcp-servers/add?ws=dev");
    expect(mcpHref({ page: "link", link: "acme-docs" })).toBe("/settings/experimental/mcp-servers/acme-docs");
    expect(settingsRouteHref({ category: "experimental", page: "mcp-servers", plugin: null, mcp: { page: "link", link: "x" } }, "workspace/folder", "dev")).toBe("/settings/experimental/mcp-servers/x?ws=dev");
    expect(parseRoute(mcpHref({ page: "link", link: "acme-docs" }))).toMatchObject({ mcp: { page: "link", link: "acme-docs" } });
  });

  it("leads the earlier addresses to the new ones, their query and fragment kept", () => {
    expect(parseRoute("/settings/mcp")).toEqual({ name: "redirect", to: "/settings/experimental/mcp-servers", keep: true, moved: "mcp" });
    expect(parseRoute("/settings/mcp/add")).toEqual({ name: "redirect", to: "/settings/experimental/mcp-servers/add", keep: true });
    const link = parseRoute("/settings/mcp/linear");
    expect(link).toEqual({ name: "redirect", to: "/settings/experimental/mcp-servers/linear", keep: true });
    expect(link.name === "redirect" ? redirectTarget(link, "?ws=dev", "#mcp-edit") : null).toBe("/settings/experimental/mcp-servers/linear?ws=dev#mcp-edit");
    expect(parseRoute("/settings/mcp/Linear").name).toBe("not-found");
    expect(parseRoute("/settings/mcp/linear/tools").name).toBe("not-found");
  });
});

describe("what a link's row draws", () => {
  it("gives each status a tone and says which need the person", () => {
    expect(statusTone({ state: "connected" })).toBe("ok");
    expect(statusTone({ state: "needsSignIn", reason: "expired" })).toBe("wait");
    expect(statusTone({ state: "failing", reason: "timeout" })).toBe("bad");
    expect(statusTone({ state: "unchecked" })).toBe("off");
    expect(needsYou(link({ status: { state: "failing", reason: "x" } }))).toBe(true);
    expect(needsYou(link())).toBe(false);
  });

  it("reads the host, and where a local address is", () => {
    expect(hostOf("https://mcp.linear.app/mcp")).toBe("mcp.linear.app");
    expect(hostOf("http://10.0.0.5:8080/mcp")).toBe("10.0.0.5:8080");
    expect(hostOf("not a url")).toBe("not a url");
    expect(localKindOf("127.0.0.1")).toBe("loopback");
    expect(localKindOf("localhost:3000")).toBe("loopback");
    expect(localKindOf("192.168.1.20")).toBe("private");
  });

  it("marks a link by its first letter, whole", () => {
    expect(markOf(" linear")).toBe("L");
    expect(markOf("élan")).toBe("É");
    expect(markOf("")).toBe("?");
  });

  it("estimates the tokens of the tools on and approved, characters ÷ 4", () => {
    const t = tool("a", { description: "x".repeat(400 - 1 - JSON.stringify({ type: "object" }).length) });
    expect(costTokens([t])).toBe(100);
    expect(costTokens([t, tool("b", { on: false }), tool("c", { approved: false })])).toBe(100);
    expect(costTokens([])).toBe(0);
    const big = Array.from({ length: 30 }, (_, i) => tool(`t${i}`, { description: "y".repeat(300) }));
    expect(costTokens(big) % 100).toBe(0);
  });

  it("keeps a description's first line", () => {
    expect(firstLine("One.\r\nTwo.")).toBe("One.");
    expect(firstLine("")).toBe("");
  });
});

describe("the draft sent", () => {
  it("leaves out blank optional fields, and a secret its authentication does not take", () => {
    const fields = { ...EMPTY_FIELDS, id: " linear ", name: "Linear", url: "https://mcp.linear.app/mcp ", auth: "none" as const };
    expect(draftOf(fields, "ignored")).toEqual({ id: "linear", name: "Linear", url: "https://mcp.linear.app/mcp", auth: "none" });
    expect(draftOf({ ...fields, auth: "header", headerName: "X-Api-Key", timeout: "30", localAddress: "10.0.0.5" }, "s3cret")).toEqual({
      id: "linear", name: "Linear", url: "https://mcp.linear.app/mcp", auth: "header", headerName: "X-Api-Key", callTimeoutSeconds: 30,
      localAddress: "10.0.0.5", secret: "s3cret",
    });
    expect(draftOf({ ...fields, auth: "bearer" }, "")).not.toHaveProperty("secret");
  });

  it("sends the client id for OAuth only, and reads it back to edit", () => {
    const fields = { ...EMPTY_FIELDS, id: "linear", name: "Linear", url: "https://mcp.linear.app/mcp", clientId: " papote-client " };
    expect(draftOf({ ...fields, auth: "oauth" }, "ignored")).toEqual({ id: "linear", name: "Linear", url: "https://mcp.linear.app/mcp", auth: "oauth", clientId: "papote-client" });
    expect(draftOf({ ...fields, auth: "bearer" }, "")).not.toHaveProperty("clientId");
    expect(draftOf({ ...fields, auth: "oauth", clientId: "  " }, "")).not.toHaveProperty("clientId");
    expect(fieldsOf(link({ auth: "oauth", clientId: "abc" })).clientId).toBe("abc");
    expect(fieldsOf(link()).clientId).toBe("");
  });

  it("suggests an id from a name", () => {
    expect(suggestId("Acme docs")).toBe("acme-docs");
    expect(suggestId("  42 Élan Vital!! ")).toBe("elan-vital");
    expect(suggestId("x".repeat(40))).toHaveLength(24);
  });

  it("asks the secret again for a new origin or kind of authentication", () => {
    const saved = link();
    expect(editNeedsSecret(saved, fieldsOf(saved))).toBe(false);
    expect(editNeedsSecret(saved, { ...fieldsOf(saved), url: "https://mcp.linear.app/v2" })).toBe(false);
    expect(editNeedsSecret(saved, { ...fieldsOf(saved), url: "https://other.example/mcp" })).toBe(true);
    expect(editNeedsSecret(saved, { ...fieldsOf(saved), auth: "header", headerName: "X" })).toBe(true);
    expect(editNeedsSecret(saved, { ...fieldsOf(saved), auth: "none" })).toBe(false);
  });
});

describe("a refusal", () => {
  it("names its field from the server's words", () => {
    expect(fieldOfInvalid(failure(codes.invalidParams, "invalid id: link id \"mcp\" is reserved for Papote"))).toBe("id");
    expect(fieldOfInvalid(failure(codes.invalidParams, "the name must be 1 to 60 characters"))).toBe("name");
    expect(fieldOfInvalid(failure(codes.invalidParams, "the address has no host"))).toBe("url");
    expect(fieldOfInvalid(failure(codes.invalidParams, "a custom header needs its name"))).toBe("headerName");
    expect(fieldOfInvalid(failure(codes.invalidParams, "the header value must be visible ASCII characters"))).toBe("secret");
    expect(fieldOfInvalid(failure(codes.invalidParams, "something else"))).toBeNull();
    expect(fieldOfInvalid(failure(codes.conflict, "the address"))).toBeNull();
  });

  it("reads `the header name must be …` as the header name, not the name", () => {
    expect(fieldOfInvalid(failure(codes.invalidParams, "the header name must be a valid HTTP header name"))).toBe("headerName");
  });

  it("takes the field from error.data before the words", () => {
    const named = (field: string, message = "the name must be 1 to 60 characters") => failure(codes.invalidParams, message, { field });
    expect(fieldOfInvalid(named("url"))).toBe("url");
    expect(fieldOfInvalid(named("headerName"))).toBe("headerName");
    expect(fieldOfInvalid(named("callTimeoutSeconds", "x"))).toBe("timeout");
    expect(invalidFieldOf(named("localAddress"))).toBe("localAddress");
    // The form has no field for these: shown above the buttons.
    expect(fieldOfInvalid(named("localAddress"))).toBeNull();
    expect(fieldOfInvalid(named("tools"))).toBeNull();
    // Data without a known field is not guessed from the words.
    expect(fieldOfInvalid(named("bogus"))).toBeNull();
  });

  it("reads McpRefusalData, and nothing else", () => {
    expect(mcpRefusalOf(failure(codes.conflict, "x", { reason: "plugin-clash" }))).toEqual({ reason: "plugin-clash" });
    expect(mcpRefusalOf(failure(codes.conflict, "x", { reason: "needs-confirmation", local: { address: "10.0.0.5", kind: "private" } })))
      .toEqual({ reason: "needs-confirmation", local: { address: "10.0.0.5", kind: "private" } });
    expect(mcpRefusalOf(failure(codes.conflict, "x", { reason: "needs-confirmation", local: { address: 5, kind: "private" } }))).toBeNull();
    expect(mcpRefusalOf(failure(codes.conflict, "x", { reason: "locked" }))).toBeNull();
    expect(mcpRefusalOf(failure(codes.notFound, "x", { reason: "failed" }))).toBeNull();
    expect(mcpRefusalOf(new Error("x"))).toBeNull();
  });
});

/** A flow whose calls answer what the test gives, recording what they were sent. */
function flowWith(answers: (DraftTest | Error)[], workspace: string | null = "dev") {
  const sent: { tested: LinkDraft[]; added: { draft: LinkDraft; tools: readonly string[]; ws: string | null }[]; enabled: string[] } = { tested: [], added: [], enabled: [] };
  const deps: AddFlowDeps = {
    test: (draft) => {
      sent.tested.push(draft);
      const a = answers.shift();
      return a instanceof Error || a === undefined ? Promise.reject(a ?? new Error("no answer")) : Promise.resolve(a);
    },
    add: (draft, tools, ws) => { sent.added.push({ draft, tools, ws }); return Promise.resolve(link({ id: draft.id })); },
    enable: (ws, id) => { sent.enabled.push(`${ws}:${id}`); return Promise.resolve(link({ id })); },
    locked: () => false,
    messageOf: (e) => (e instanceof Error ? e.message : String(e)),
    taken: () => [],
    problemText: (problem) => problem,
  };
  return { flow: createMcpAddFlow(deps, workspace), sent };
}
const connected = (names: string[]): DraftTest => ({
  outcome: "connected", protocol: { era: "modern", version: "2026-07-28" }, serverName: "Linear MCP", instructions: null,
  tools: names.map((n) => tool(n, { on: false, approved: false })), faults: [],
});

describe("the add form", () => {
  it("follows the name with the id until one is typed", () => {
    const { flow } = flowWith([]);
    flow.setField("name", "Acme docs");
    expect(flow.state.fields.id).toBe("acme-docs");
    flow.setField("id", "acme");
    flow.setField("name", "Acme documentation");
    expect(flow.state.fields.id).toBe("acme");
  });

  it("offers Add only after a Test that connected, ticks every tool, and sends the ticked ones", async () => {
    const { flow, sent } = flowWith([connected(["search", "delete"])]);
    flow.setField("name", "Linear");
    flow.setField("url", "https://mcp.linear.app/mcp");
    flow.setField("auth", "bearer");
    expect(flow.canAdd()).toBe(false);
    expect(await flow.add("tok")).toBeNull();
    await flow.test("tok");
    expect(sent.tested[0]).toMatchObject({ id: "linear", auth: "bearer", secret: "tok" });
    expect(flow.canAdd()).toBe(true);
    expect({ ...flow.state.ticked }).toEqual({ search: true, delete: true });
    flow.tick("delete", false);
    flow.pickWorkspace("mkt", true);
    const added = await flow.add("tok");
    expect(added?.id).toBe("linear");
    expect(sent.added).toEqual([{ draft: expect.objectContaining({ secret: "tok" }) as unknown, tools: ["search"], ws: "dev" }]);
    expect(sent.enabled).toEqual(["mkt:linear"]);
  });

  it("goes back to untested when a field or the secret changes", async () => {
    const { flow } = flowWith([connected(["a"]), connected(["a"])]);
    flow.setField("name", "A");
    flow.setField("url", "https://a.example/mcp");
    await flow.test("");
    expect(flow.canAdd()).toBe(true);
    flow.setField("url", "https://other.example/mcp");
    expect(flow.state.test.kind).toBe("idle");
    expect(flow.canAdd()).toBe(false);
    await flow.test("");
    flow.secretChanged();
    expect(flow.canAdd()).toBe(false);
  });

  it("asks to confirm a local address, sends it on the next Test, and forgets it for a new address", async () => {
    const local = { address: "192.168.1.20", kind: "private" as const };
    const { flow, sent } = flowWith([{ outcome: "needsConfirmation", local }, connected(["a"])]);
    flow.setField("name", "Lab");
    flow.setField("url", "https://192.168.1.20/mcp");
    await flow.test("");
    expect(flow.state.test).toEqual({ kind: "confirm", local });
    flow.confirmLocal(true);
    expect(flow.state.test.kind).toBe("confirm");
    expect(flow.state.fields.localAddress).toBe("192.168.1.20");
    await flow.test("");
    expect(sent.tested[1]?.localAddress).toBe("192.168.1.20");
    flow.setField("url", "https://192.168.1.21/mcp");
    expect(flow.state.fields.localAddress).toBeNull();
  });

  it("puts a refusal by its field, and a failed connection as the outcome", async () => {
    const { flow } = flowWith([
      failure(codes.invalidParams, "the address has no host"),
      { outcome: "failed", reason: "did not answer in 10 s" },
    ]);
    flow.setField("name", "X");
    flow.setField("url", "https://refused.example/mcp");
    await flow.test("");
    expect(flow.state.errors.url).toBe("the address has no host");
    expect(flow.state.test.kind).toBe("idle");
    flow.setField("url", "https://x.example/mcp");
    expect(flow.state.errors.url).toBeUndefined();
    await flow.test("");
    expect(flow.state.test).toEqual({ kind: "failed", reason: "did not answer in 10 s" });
    expect(flow.canAdd()).toBe(false);
  });

  it("adds an OAuth server with no Test, no tool and its client id, then turns it on where ticked", async () => {
    const { flow, sent } = flowWith([], "dev");
    flow.setField("name", "Linear");
    flow.setField("url", "https://mcp.linear.app/mcp");
    flow.setField("auth", "oauth");
    flow.setField("clientId", "papote");
    expect(flow.addsUntested()).toBe(true);
    expect(flow.canAdd()).toBe(true);
    await flow.test("");
    expect(sent.tested).toHaveLength(0);
    flow.pickWorkspace("work", true);
    const added = await flow.add("");
    expect(added?.id).toBe("linear");
    expect(sent.added).toEqual([{ draft: { id: "linear", name: "Linear", url: "https://mcp.linear.app/mcp", auth: "oauth", clientId: "papote" }, tools: [], ws: "dev" }]);
    expect(sent.enabled).toEqual(["work:linear"]);
  });

  it("names the client id a refusal is about", () => {
    expect(fieldOfInvalid(failure(codes.invalidParams, "bad", { field: "clientId" }))).toBe("clientId");
    expect(fieldOfInvalid(failure(codes.invalidParams, "the client id must be 1 to 200 visible characters"))).toBe("clientId");
  });
});

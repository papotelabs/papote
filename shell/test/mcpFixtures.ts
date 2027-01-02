// Fixtures for the MCP link screens' tests: a link as the `mcpLinks` topic lists it, and its tools.

import type { LinkTool } from "@bindings/LinkTool";
import type { McpLinkView } from "@bindings/McpLinkView";

export function toolOf(name: string, over: Partial<LinkTool> = {}): LinkTool {
  return {
    serverName: name, name, title: null, description: `Does ${name}.`, inputSchema: { type: "object" },
    hints: { readOnly: null, destructive: null, idempotent: null, openWorld: null },
    hash: `hash-${name}`, approved: true, on: true, size: "medium", ...over,
  };
}

export function linkOf(over: Partial<McpLinkView> = {}): McpLinkView {
  return {
    on: [], secrets: null, id: "linear", name: "Linear", url: "https://mcp.linear.app/mcp", auth: "none", headerName: null, clientId: null,
    localAddress: null, callTimeoutSeconds: 60, tools: [], faults: [], status: { state: "connected" }, checkedAt: null, protocol: null, ...over,
  };
}

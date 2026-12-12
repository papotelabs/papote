// The MCP links' wire (wiki: External MCP servers › Methods): `mcp.list`, `mcp.test`, `mcp.add`,
// `mcp.update`, `mcp.check`, `mcp.remove`, `mcp.enable`, `mcp.setTool`, `mcp.signIn` and
// `mcp.cancelSignIn`. Every shape is a generated binding.

import type { DraftTest } from "@bindings/DraftTest";
import type { McpAddParams } from "@bindings/McpAddParams";
import type { McpEnableParams } from "@bindings/McpEnableParams";
import type { McpLinkParams } from "@bindings/McpLinkParams";
import type { McpLinkResult } from "@bindings/McpLinkResult";
import type { McpLinksSnapshot } from "@bindings/McpLinksSnapshot";
import type { McpSignInResult } from "@bindings/McpSignInResult";
import type { McpSetToolParams } from "@bindings/McpSetToolParams";
import type { McpTestParams } from "@bindings/McpTestParams";
import type { McpUpdateParams } from "@bindings/McpUpdateParams";

export interface McpMethods {
  /** Every link; the topic `mcpLinks` carries the same list. */
  "mcp.list": { params: Record<string, never>; result: McpLinksSnapshot };
  /** Connects with a draft and answers what it found; creates nothing. `-32602` for a refused field. */
  "mcp.test": { params: McpTestParams; result: DraftTest };
  /** Saves a tested draft with its secret and the tools ticked; `-32002` `McpRefusalData` when it cannot be reached. */
  "mcp.add": { params: McpAddParams; result: McpLinkResult };
  /** A link's fields; a new address or kind of authentication needs the secret again. */
  "mcp.update": { params: McpUpdateParams; result: McpLinkResult };
  /** Checks a saved link again (the row's Test). */
  "mcp.check": { params: McpLinkParams; result: McpLinkResult };
  /** Removes a link, its secrets and its rows. */
  "mcp.remove": { params: McpLinkParams; result: Record<string, never> };
  /** On or off in one workspace; `-32002` `plugin-clash` when a plugin of its id is added there. */
  "mcp.enable": { params: McpEnableParams; result: McpLinkResult };
  /** A tool's switch, size or approval. */
  "mcp.setTool": { params: McpSetToolParams; result: McpLinkResult };
  /** Starts an OAuth sign-in: the authorize address to open; its end is the link's status on the topic. */
  "mcp.signIn": { params: McpLinkParams; result: McpSignInResult };
  /** Ends a running sign-in; none running is no error. */
  "mcp.cancelSignIn": { params: McpLinkParams; result: Record<string, never> };
}

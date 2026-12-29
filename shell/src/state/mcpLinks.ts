// Settings › MCP servers' wire as views use it (wiki: External MCP servers › The settings page):
// the topic `mcpLinks` (every link, its status, tools and workspaces) and the `mcp.*` calls. The
// rules the page draws from are mcpLinkRules.ts. A secret the person types passes through here to
// the request only: it is read from its field when Test, Add or Save is pressed and kept nowhere.

import type { DraftTest } from "@bindings/DraftTest";
import type { LinkDraft } from "@bindings/LinkDraft";
import type { McpLinkView } from "@bindings/McpLinkView";
import type { McpLinksSnapshot } from "@bindings/McpLinksSnapshot";
import type { Size } from "@bindings/Size";
import type { Accessor } from "solid-js";
import type { TopicState } from "../api/topics";
import { connection, topics, useTopic } from "./client";

/** The topic `mcpLinks` while the calling component lives; `active` false holds none (Try again). */
export function useMcpLinks(active: Accessor<boolean> = () => true): Accessor<TopicState<McpLinksSnapshot>> {
  return useTopic<McpLinksSnapshot>(() => (active() ? "mcpLinks" : null));
}

/** Whether link `id` is in the list a view holds now; null: no view holds the list, so unknown. Not tracked. */
export function linkListed(id: string): boolean | null {
  const list = topics.peek("mcpLinks") as McpLinksSnapshot | undefined;
  return list === undefined ? null : list.links.some((l) => l.id === id);
}

/* ---------- The calls ---------- */

export function testDraft(draft: LinkDraft): Promise<DraftTest> {
  return connection.request("mcp.test", { draft });
}

export async function addLink(draft: LinkDraft, tools: readonly string[], workspace: string | null): Promise<McpLinkView> {
  const params = workspace === null ? { draft, tools: [...tools] } : { draft, tools: [...tools], workspace };
  return (await connection.request("mcp.add", params)).link;
}

export async function updateLink(draft: LinkDraft): Promise<McpLinkView> {
  return (await connection.request("mcp.update", { draft })).link;
}

export async function checkLink(link: string): Promise<McpLinkView> {
  return (await connection.request("mcp.check", { link })).link;
}

export async function removeLink(link: string): Promise<void> {
  await connection.request("mcp.remove", { link });
}

export async function enableLink(workspace: string, link: string, on: boolean): Promise<McpLinkView> {
  return (await connection.request("mcp.enable", { workspace, link, on })).link;
}

/** One tool's switch, size or approval; the fields left out keep their value. */
export async function setLinkTool(link: string, tool: string, change: { on?: boolean; size?: Size; approve?: boolean }): Promise<McpLinkView> {
  return (await connection.request("mcp.setTool", { link, tool, ...change })).link;
}

/** Starts an OAuth sign-in of a saved link: the address to open in the browser. */
export function signInLink(link: string): Promise<{ address: string }> {
  return connection.request("mcp.signIn", { link });
}

/** Ends a running sign-in. */
export async function cancelSignIn(link: string): Promise<void> {
  await connection.request("mcp.cancelSignIn", { link });
}

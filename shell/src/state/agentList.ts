// The agents of a workspace for Settings › Agents (wiki: Agent protocol, Settings › Agents): the
// topic `workspace/<slug>/agents`, and Show me, which opens a workspace agent's file through the
// owner of `file:` links (the Files tab), as a link chip does. The pure part is agentEntries.ts.

import type { AgentsSnapshot } from "@bindings/AgentsSnapshot";
import type { Accessor } from "solid-js";
import type { TopicState } from "../api/topics";
import { at } from "./agentStrings";
import { connection, useTopic } from "./client";
import { openResolved } from "./links";
import { fileLink } from "./agentEntries";
import { statusLinkRoute } from "./statusLink";

/** Subscribes to a workspace's agents while the caller lives. */
export function useAgents(slug: Accessor<string | null>): Accessor<TopicState<AgentsSnapshot>> {
  return useTopic<AgentsSnapshot>(() => {
    const s = slug();
    return s === null ? null : `workspace/${s}/agents`;
  });
}

/**
 * Opens agent `name`'s file in the Files tab: its own, or its override, which the server writes
 * from the original first when it is missing. Throws as {@link openWorkspaceFile}.
 */
export async function openAgentFile(workspace: string, name: string): Promise<string> {
  const { path } = await connection.request("settings.agentFile", { workspace, agent: name });
  await openWorkspaceFile(workspace, path);
  return path;
}

/**
 * Opens a workspace file where `file:` links open (the Files tab), keeping the open conversation.
 * Throws with the owner's words when it cannot: no plugin opens files here, or the file is gone.
 */
export async function openWorkspaceFile(workspace: string, path: string): Promise<void> {
  // The owner of `file:` links is the one that opens it; without one, `error` is `no-owner`.
  const answer = await connection.request("link.resolve", { workspace, links: [fileLink(path)] });
  const first = answer.results[0];
  if (first === undefined) throw new Error(at("showMe.noAnswer"));
  if ("error" in first) throw new Error(first.error === "no-owner" ? at("showMe.noOwner") : first.message ?? first.error);
  if (statusLinkRoute(first.route) === null) throw new Error(at("showMe.badRoute", { route: first.route }));
  openResolved(first);
}

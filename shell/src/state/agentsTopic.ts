// A workspace's agents, the topic `workspace/<slug>/agents` (wiki: Agent protocol), apart from
// agentList.ts's actions so that what reads it everywhere (an agent's avatar, ui/brand/Avatar.tsx)
// pulls in nothing more. Every holder of one workspace's topic shares one subscription (api/topics.ts
// counts them): a list of a hundred avatars subscribes once, and a null workspace not at all.

import type { AgentEntry } from "@bindings/AgentEntry";
import type { AgentsSnapshot } from "@bindings/AgentsSnapshot";
import { createMemo, type Accessor } from "solid-js";
import type { TopicState } from "../api/topics";
import type { FileLook } from "../ui/brand/agentLook";
import { useTopic } from "./client";

/** Subscribes to a workspace's agents while the caller lives; null: nothing. */
export function useAgents(slug: Accessor<string | null>): Accessor<TopicState<AgentsSnapshot>> {
  return useTopic<AgentsSnapshot>(() => {
    const s = slug();
    return s === null ? null : `workspace/${s}/agents`;
  });
}

/** What agent `name`'s file sets of its look in `agents`; null for no list yet, a name not in it, or a file that sets none. */
export function fileLookOf(agents: readonly AgentEntry[] | undefined, name: string): FileLook | null {
  const entry = agents?.find((a) => a.name === name);
  if (!entry || (entry.icon === undefined && entry.color === undefined)) return null;
  return { icon: entry.icon, color: entry.color };
}

const sameLook = (a: FileLook | null, b: FileLook | null): boolean => a === b || (a !== null && b !== null && a.icon === b.icon && a.color === b.color);

/**
 * What agent `name()`'s own file sets of its look in workspace `slug()`, kept up to date as the list
 * changes; null while the list loads, for an agent not in it, or with no workspace.
 */
export function useFileLook(slug: Accessor<string | null>, name: Accessor<string>): Accessor<FileLook | null> {
  const agents = useAgents(slug);
  return createMemo(() => fileLookOf(agents().data?.agents, name()), null, { equals: sameLook });
}

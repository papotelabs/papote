// Settings › Agents' pure part (wiki: Agent protocol, The agent file and Settings › Agents): the
// workspace's agents grouped by origin, and how a file's model, effort and tools are named.

import type { AgentEntry } from "@bindings/AgentEntry";
import type { AgentModel } from "@bindings/AgentModel";
import { at } from "./agentStrings";

/** One group of the page: Papote's own, the workspace's files, or one plugin's. */
export interface AgentGroup {
  /** `papote`, `workspace` or `plugin:<id>`: stable, for `data-` and `<For>`. */
  key: string;
  /** The plugin's id, for a plugin's group. */
  plugin: string | null;
  agents: AgentEntry[];
}

const keyOf = (agent: AgentEntry): string =>
  agent.origin.kind === "plugin" ? `plugin:${agent.origin.plugin}` : agent.origin.kind;

/**
 * The agents by origin, in the server's order (the Assistant, the workspace's files by path, the
 * plugins' by plugin and path): a group per origin, in the order each first appears.
 */
export function groupAgents(agents: readonly AgentEntry[]): AgentGroup[] {
  const groups: AgentGroup[] = [];
  const byKey = new Map<string, AgentGroup>();
  for (const agent of agents) {
    const key = keyOf(agent);
    let group = byKey.get(key);
    if (!group) {
      group = { key, plugin: agent.origin.kind === "plugin" ? agent.origin.plugin : null, agents: [] };
      byKey.set(key, group);
      groups.push(group);
    }
    group.agents.push(agent);
  }
  return groups;
}

/** The file's `model` as written in it: a tier, `provider/model`, or "inherits". */
export function modelText(model: AgentModel | undefined): string {
  if (model === undefined) return at("inherits");
  if (model.kind === "exact") return at("exact", { provider: model.provider, model: model.model });
  switch (model.tier) {
    case "fast": return at("tier.fast");
    case "balanced": return at("tier.balanced");
    case "best": return at("tier.best");
  }
}

/** A list of tool names in the locale's way of listing (`a, b, c`). */
function listOf(names: readonly string[]): string {
  return new Intl.ListFormat(undefined, { style: "short", type: "unit" }).format(names);
}

/** The tools summary: the allowlist (absent: every tool here), then what is denied. */
export function toolsText(agent: Pick<AgentEntry, "tools" | "disallowedTools">, workspace: string): string {
  const denied = agent.disallowedTools;
  if (agent.tools === undefined) {
    return denied.length === 0 ? at("tools.all", { workspace }) : at("tools.withNot", { tools: at("tools.all", { workspace }), denied: listOf(denied) });
  }
  const allowed = agent.tools.length === 0 ? at("tools.none") : listOf(agent.tools);
  return denied.length === 0 ? allowed : at("tools.withNot", { tools: allowed, denied: listOf(denied) });
}

/** How many things of its file were ignored: unknown keys, tools without an equivalent, a bare model id. */
export function ignoredCount(agent: Pick<AgentEntry, "ignored" | "unmappedTools" | "ignoredModel">): number {
  return agent.ignored.length + agent.unmappedTools.length + (agent.ignoredModel === undefined ? 0 : 1);
}

/** Whether Show me can open the agent's file: a workspace file; a plugin's is in its own folder. */
export function opensInFiles(agent: AgentEntry): agent is AgentEntry & { path: string } {
  return agent.origin.kind === "workspace" && agent.path !== undefined;
}

/** Where the workspace's override of Papote's or a plugin's agent `name` goes (`.papote/agents/overrides/<name>.md`). */
export function overridePathOf(name: string): string {
  return `.papote/agents/overrides/${name}.md`;
}

/**
 * The file button of an agent's row: `open` its own workspace file, open its `override`, or
 * `customize` (write the override from the original, then open it); `null` for none (a file that
 * does not load, which cannot be overridden).
 */
export function fileAction(agent: AgentEntry): "open" | "override" | "customize" | null {
  if (opensInFiles(agent)) return "open";
  if (agent.origin.kind === "workspace") return null;
  if (agent.overridePath !== undefined) return "override";
  return agent.problem === undefined ? "customize" : null;
}

/** The `file:` link of a workspace path, as messages write them (`file:src/main.rs`). */
export function fileLink(path: string): string {
  return `file:${path}`;
}

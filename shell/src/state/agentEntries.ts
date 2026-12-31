// Settings › Agents' pure part (wiki: Agent protocol, The agent file and Settings › Agents): the
// workspace's agents grouped by origin, and how a file's model, effort and tools are named.

import type { AgentEntry } from "@bindings/AgentEntry";
import type { AgentModel } from "@bindings/AgentModel";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { TierUse } from "@bindings/TierUse";
import { at } from "./agentStrings";
import { providerLabel } from "./pame";
import { tierName } from "./tiers";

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

/** A word with its first letter raised, as the options beside it are written ("Not set", "High"). */
export const capitalised = (word: string): string => word.charAt(0).toUpperCase() + word.slice(1);

/**
 * An agent's name to read in Settings: a plugin's agent that has no label of its own (`wiki.writer`)
 * is named by its own part ("Writer"), its plugin being the group's heading; the id stays beside it.
 */
export function agentDisplayName(agent: Pick<AgentEntry, "name" | "origin">, label: string): string {
  if (agent.origin.kind !== "plugin" || label !== agent.name) return label;
  return capitalised(agent.name.slice(agent.name.indexOf(".") + 1).replaceAll(/[-_.]+/g, " "));
}

/** What a file's tier came to when it is not the model it asks for, in words; null when it is, or the file names none. */
export function tierWarning(options: ChoiceOptions | null, use: TierUse | undefined): string | null {
  if (use === undefined || use.used === use.asked) return null;
  const provider = providerLabel(options, use.provider);
  return use.used === null ? at("tier.none", { provider }) : at("tier.standsIn", { asked: tierName(use.asked), provider, used: tierName(use.used) });
}

/** The warnings two rows or more have alike, each once with how many rows have it. */
export function sharedWarnings(warnings: readonly (string | null)[]): { text: string; count: number }[] {
  const counts = new Map<string, number>();
  for (const w of warnings) if (w !== null) counts.set(w, (counts.get(w) ?? 0) + 1);
  return [...counts].filter(([, count]) => count > 1).map(([text, count]) => ({ text, count }));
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

/** How many things of its file were ignored: unknown keys, tools without an equivalent, a bare model id, bad values (an `icon`, a `color`). */
export function ignoredCount(agent: Pick<AgentEntry, "ignored" | "unmappedTools" | "ignoredModel" | "ignoredValues">): number {
  return agent.ignored.length + agent.unmappedTools.length + (agent.ignoredModel === undefined ? 0 : 1) + (agent.ignoredValues?.length ?? 0);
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

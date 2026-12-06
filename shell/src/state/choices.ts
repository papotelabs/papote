// What the agent chip offers (`conversation.choices`), loaded on each `hello` like the workspace
// list, the change of a conversation's choice (`conversation.choose`), and each agent's default
// in a workspace (Settings › Agents: `settings.agents`, `settings.setAgentDefault`). A
// conversation's new values come back on its topic; views read them there, not from the result.

import type { AgentDefault } from "@bindings/AgentDefault";
import type { AgentDefaultView } from "@bindings/AgentDefaultView";
import type { GeneralAgentDefaultView } from "@bindings/GeneralAgentDefaultView";
import { generalDefaultParams } from "./agentDefaultEdit";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { AgentOption } from "@bindings/AgentOption";
import { createStore, reconcile } from "solid-js/store";
import { connection, messageOf } from "./client";

export const [choices, setChoices] = createStore<{
  status: "loading" | "ready" | "error";
  error: string | null;
  options: ChoiceOptions | null;
}>({ status: "loading", error: null, options: null });

/** Lists the options again: on each `hello`, and from the panel's Try again. */
export function loadChoices(): void {
  setChoices({ status: "loading", error: null });
  connection.request("conversation.choices", {}).then(
    (options) => { setChoices({ status: "ready", error: null, options }); },
    (error: unknown) => { setChoices({ status: "error", error: messageOf(error) }); },
  );
}
connection.onReady(loadChoices);

/**
 * The agents the chip offers in each workspace (`conversation.choices` with `workspace`): the
 * Assistant and the workspace's loaded agent files. A workspace not listed yet, or whose list
 * failed, falls back to `choices.options.agents` (agentsOf).
 */
export const [workspaceAgents, setWorkspaceAgents] = createStore<Record<string, AgentOption[]>>({});
const listing = new Set<string>();

/** Lists a workspace's agents again (a chip shown or opened there); one request at a time per workspace. */
export function loadWorkspaceAgents(workspace: string): void {
  if (listing.has(workspace)) return;
  listing.add(workspace);
  connection.request("conversation.choices", { workspace }).then(
    (options) => { setWorkspaceAgents(workspace, reconcile(options.agents, { key: "name" })); },
    // The chip keeps the list it had, else the global one: a failure here has nothing of its own to show.
    () => undefined,
  ).finally(() => { listing.delete(workspace); });
}

/** The agents offered in `workspace`; outside any, or before its list arrives, the global list. */
export function agentsOf(workspace: string | null): readonly AgentOption[] | undefined {
  return (workspace === null ? undefined : workspaceAgents[workspace]) ?? choices.options?.agents;
}

/** Changes a conversation's agent, provider, model or effort; applies from its next turn. */
export async function chooseFor(conversation: string, choice: ChoicePatch): Promise<void> {
  await connection.request("conversation.choose", { conversation, choice });
}

/** Settings › Agents for a workspace: each agent's default there and what it resolves to now. */
export async function listAgentDefaults(workspace: string): Promise<AgentDefaultView[]> {
  const result = await connection.request("settings.agents", { workspace });
  return result.agents;
}

/** Sets an agent's default in a workspace, or clears it with null; answers its new row. */
export async function setAgentDefault(workspace: string, agent: string, value: AgentDefault | null): Promise<AgentDefaultView> {
  return connection.request("settings.setAgentDefault", { workspace, agent, default: value });
}

/** The workspace's general agent default, and whether it is skipped as unavailable. */
export async function getGeneralAgentDefault(workspace: string): Promise<GeneralAgentDefaultView> {
  return connection.request("settings.generalAgentDefault", { workspace });
}

/** Replaces the workspace's general agent default (null clears it); answers the new view. */
export async function setGeneralAgentDefault(workspace: string, value: AgentDefault | null): Promise<GeneralAgentDefaultView> {
  return connection.request("settings.setGeneralAgentDefault", generalDefaultParams(workspace, value));
}

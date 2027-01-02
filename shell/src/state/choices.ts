// What the agent chip offers (`conversation.choices`), loaded on each `hello` like the workspace
// list and again after each change of the provider list (`refreshChoices`, state/providersFollow.ts),
// the latest answer winning (latest.ts); the change of a conversation's choice (`conversation.choose`), and each agent's default
// in a workspace (Settings › Agents: `settings.agents`, `settings.setAgentDefault`). A
// conversation's new values come back on its topic; views read them there, not from the result.

import type { AgentDefault } from "@bindings/AgentDefault";
import type { AgentDefaultView } from "@bindings/AgentDefaultView";
import type { GeneralAgentDefaultView } from "@bindings/GeneralAgentDefaultView";
import { generalDefaultParams } from "./agentDefaultEdit";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { ChoiceField } from "@bindings/ChoiceField";
import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { AgentOption } from "@bindings/AgentOption";
import type { TiersView } from "@bindings/TiersView";
import { createStore, reconcile } from "solid-js/store";
import { RpcFailure, codes } from "../api/rpc";
import { connection, messageOf } from "./client";
import { latestAnswer, type Latest } from "./latest";

export const [choices, setChoices] = createStore<{
  status: "loading" | "ready" | "error";
  error: string | null;
  options: ChoiceOptions | null;
}>({ status: "loading", error: null, options: null });

const choicesAnswer = latestAnswer();

/** Lists the options again: on each `hello`, and from the panel's Retry; the last asked wins. */
export function loadChoices(): void {
  setChoices({ status: "loading", error: null });
  askChoices();
}

/**
 * Lists the options again after the provider list changed (a provider's models added or removed):
 * options shown stay shown, still `ready`, until the new ones answer, so no picker flickers to
 * "Loading"; with none shown yet, as `loadChoices`. Only the offer changes: a conversation's
 * chosen model, a draft and the saved default are the server's and the person's, and stay.
 */
export function refreshChoices(): void {
  if (choices.status === "ready" && choices.options !== null) askChoices();
  else loadChoices();
}

function askChoices(): void {
  void choicesAnswer.run(
    () => connection.request("conversation.choices", {}),
    (options) => { setChoices({ status: "ready", error: null, options }); },
    (error) => { setChoices({ status: "error", error: messageOf(error) }); },
  );
}

/**
 * The agents the chip offers in each workspace (`conversation.choices` with `workspace`): the
 * Assistant and the workspace's loaded agent files. A workspace not listed yet, or whose list
 * failed, falls back to `choices.options.agents` (agentsOf).
 */
export const [workspaceAgents, setWorkspaceAgents] = createStore<Record<string, AgentOption[] | undefined>>({});
const listing = new Set<string>();
const agentAnswers = new Map<string, Latest>();

/** Forgets a workspace's list: it is gone, and its chip falls back to the global one. */
function forgetWorkspaceAgents(workspace: string): void {
  agentAnswers.delete(workspace);
  setWorkspaceAgents(workspace, undefined);
}

/** Lists a workspace's agents again (a chip shown or opened there); one request at a time per workspace. */
export function loadWorkspaceAgents(workspace: string): void {
  if (listing.has(workspace)) return;
  listing.add(workspace);
  const latest = agentAnswers.get(workspace) ?? latestAnswer();
  agentAnswers.set(workspace, latest);
  void latest.run(
    () => connection.request("conversation.choices", { workspace }),
    (options) => { setWorkspaceAgents(workspace, reconcile(options.agents, { key: "name" })); },
    // The chip keeps the list it had, else the global one; a workspace deleted meanwhile loses its own.
    (error) => { if (error instanceof RpcFailure && error.code === codes.notFound) forgetWorkspaceAgents(workspace); },
  ).finally(() => { listing.delete(workspace); });
}

/** On each `hello`: the options again, and the agents of every workspace listed (agent files may have changed meanwhile). */
connection.onReady(() => {
  loadChoices();
  for (const [workspace, agents] of Object.entries(workspaceAgents)) {
    if (agents === undefined) continue;
    listing.delete(workspace);
    loadWorkspaceAgents(workspace);
  }
});

/** The agents offered in `workspace`; outside any, or before its list arrives, the global list. */
export function agentsOf(workspace: string | null): readonly AgentOption[] | undefined {
  return (workspace === null ? undefined : workspaceAgents[workspace]) ?? choices.options?.agents;
}

/**
 * Changes a conversation's agent, provider, model, effort or approval level. A turn running then
 * takes the level from its next action, and a model or effort from its next model call on
 * Papote's own loop; answers the fields it keeps until the next turn (`nextTurn`, empty when no
 * turn runs or it takes them all).
 */
export async function chooseFor(conversation: string, choice: ChoicePatch): Promise<ChoiceField[]> {
  const result = await connection.request("conversation.choose", { conversation, choice });
  return result.nextTurn;
}

/** Settings › Agents for a workspace: each agent's default there and what it resolves to now. */
export async function listAgentDefaults(workspace: string): Promise<AgentDefaultView[]> {
  const result = await connection.request("settings.agents", { workspace });
  return result.agents;
}

/** Each offered provider's tiers and the model each runs (`providers.tiers`). Runs nothing. */
export async function listTiers(): Promise<TiersView> {
  return connection.request("providers.tiers", {});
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

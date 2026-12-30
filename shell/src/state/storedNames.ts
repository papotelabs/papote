// Names in the words of cards saved before Papote wrote display labels into them (PR #275): those
// words hold an agent's or a provider's id. They are resolved when drawn, never rewritten, and only
// where the words are a known template of that time, so a name is certain: the gate card of
// `papote.call_agent` (its title and its details' old opening) and the `no-tier-mapped` message
// (whose provider is the card's own field). A thing no longer offered keeps its id. Any other
// card's words are drawn as stored.

import type { AgentOption } from "@bindings/AgentOption";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { ConfirmationData } from "@bindings/ConfirmationData";
import type { TurnFailedData } from "@bindings/TurnFailedData";
import { catalogue } from "./catalog";
import { providerOf } from "./pame";

const EN = {
  /** Papote's no-tier-mapped message, as it now writes it with labels. */
  "noTier": "{agent} asks for the {tier} tier, and no tier is mapped on {provider}. Map one in Settings › Agents & models › Model tiers, or switch model.",
} as const;

const words = catalogue(EN);

const CALL_AGENT = "papote.call_agent";

/** The old gate card's title, by mode, around the agent's id: what comes before it and after it. */
const OLD_ACTIONS: readonly (readonly [string, string])[] = [
  ["Hand this conversation over to ", ""],
  ["Start a conversation with ", ""],
  ["Run ", " on a task"],
];

/** How the old details opened, by mode: the id in bold, never followed by its id in code as now. */
const OLD_DETAILS: readonly (readonly [string, string])[] = [
  ["**", "** becomes this conversation's agent"],
  ["A new conversation with **", "** starts at once"],
  ["**", "** runs inside this conversation"],
];

/** The label of the agent named `name` when it is offered; undefined when not. */
function offeredLabel(name: string, agents: readonly AgentOption[] | undefined): string | undefined {
  return agents?.find((a) => a.name === name)?.label;
}

/**
 * A confirmation's title as drawn: on an old `papote.call_agent` gate card, its agent's label in
 * place of its id; any other card's (and an agent no longer offered) as stored.
 */
export function shownAction(data: Pick<ConfirmationData, "tool" | "action" | "details">, agents: readonly AgentOption[] | undefined): string {
  if (data.tool !== CALL_AGENT) return data.action;
  for (const [i, [before, after]] of OLD_ACTIONS.entries()) {
    if (!data.action.startsWith(before) || !data.action.endsWith(after)) continue;
    const name = data.action.slice(before.length, data.action.length - after.length);
    const old = OLD_DETAILS[i];
    // Its details prove the card is of that time: the same id, in the old opening.
    if (old === undefined || !data.details.startsWith(`${old[0]}${name}${old[1]}`)) continue;
    const label = offeredLabel(name, agents);
    return label === undefined ? data.action : `${before}${label}${after}`;
  }
  return data.action;
}

/** The old no-tier-mapped message: the agent's id, the tier, then the provider's id. */
const OLD_NO_TIER = /^(.+) asks for the (fast|balanced|best) tier, and no tier is mapped on (.+)\. Map one in Settings › Providers & models, or switch model\.$/u;

/**
 * A turn-failed card's message as drawn: an old no-tier-mapped one whose provider is the card's own
 * names its agent and provider by their labels; any other as stored.
 */
export function shownFailure(
  data: Pick<TurnFailedData, "reason" | "provider" | "message">,
  agents: readonly AgentOption[] | undefined,
  options: ChoiceOptions | null,
): string {
  if (data.reason !== "no-tier-mapped") return data.message;
  const m = OLD_NO_TIER.exec(data.message);
  if (m === null || m[3] !== data.provider) return data.message;
  const agent = m[1] ?? "";
  return words.t("noTier", {
    agent: offeredLabel(agent, agents) ?? agent,
    tier: m[2] ?? "",
    provider: providerOf(options, data.provider)?.label ?? data.provider,
  });
}

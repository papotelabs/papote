// Automated notes, the view's side of the contract (wiki: Automated notes, "The panel" and "The
// host capability and the server's methods"): the `ui-agent-chip` a form picks an agent with, and
// the three acts only the person's press may do: approve an automation on this computer, run it
// now, turn it off here. Shared by the SDK, which checks before it sends, and the shell, which
// checks again (a worker is untrusted), fills in the view's own workspace and plugin (a view never
// names them) and sends the server's method itself: the plugin's backend has no way to these.

import type { AutomationState } from "../../../bindings/AutomationState.js";
import type { Effort } from "../../../bindings/Effort.js";

export type { AutomationBlocked } from "../../../bindings/AutomationBlocked.js";
export type { AutomationBlockedReason } from "../../../bindings/AutomationBlockedReason.js";
export type { AutomationLastRun } from "../../../bindings/AutomationLastRun.js";
export type { AutomationRunning } from "../../../bindings/AutomationRunning.js";
export type { Trigger } from "../../../bindings/Trigger.js";
export type { AutomationState, Effort };

/** The efforts an agent chip offers, the costliest last. */
export const EFFORTS = ["low", "medium", "high", "max"] as const satisfies readonly Effort[];

/** The longest agent, provider or model name a chip's value carries, in characters. */
export const AGENT_CHIP_TEXT_MAX = 200;

/**
 * What a `ui-agent-chip` holds, as an automation's settings keep it. `provider`, `model` (a model
 * of the provider, or a tier: `balanced`) and `effort` are optional: absent, the run resolves them
 * as a new conversation of `agent` would, and the chip shows what that is now.
 */
export interface AgentChipValue {
  /** An agent of the workspace, as the chip names it (`assistant`, `wiki.writer`). */
  agent: string;
  provider?: string;
  model?: string;
  effort?: Effort;
}

/**
 * The agent chip, as the shell draws it in a conversation's header: one chip that opens a panel
 * with Agent, Provider, Model and Effort, filled by the shell with the workspace's own agents,
 * providers, models and tiers. It has no Approval entry: a level is never kept in a shared file.
 * `label` names the field and is required. A `value` that does not read (see
 * {@link agentChipValueOf}) is refused with `bad-prop` and the chip shows the Assistant.
 */
export interface AgentChipProps {
  value: AgentChipValue;
  label: string;
}

/**
 * `change`: the person chose in the panel; `value` is the whole new value, already shown. A field
 * the person did not touch stays absent; choosing a provider or a model sets both.
 */
export interface AgentChipEvents {
  change: { value: AgentChipValue };
}

const isName = (v: unknown): v is string => typeof v === "string" && v.trim() !== "" && v.length <= AGENT_CHIP_TEXT_MAX;

/**
 * `value` as an agent chip's value, with its known fields alone; null when it is not one: no agent,
 * a field that is not a non-empty text of at most {@link AGENT_CHIP_TEXT_MAX} characters, an
 * effort that is none of {@link EFFORTS}. An absent option (or `null`) is left out.
 */
export function agentChipValueOf(value: unknown): AgentChipValue | null {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return null;
  const { agent, provider, model, effort } = value as Record<string, unknown>;
  if (!isName(agent)) return null;
  const out: AgentChipValue = { agent };
  if (provider !== undefined && provider !== null) {
    if (!isName(provider)) return null;
    out.provider = provider;
  }
  if (model !== undefined && model !== null) {
    if (!isName(model)) return null;
    out.model = model;
  }
  if (effort !== undefined && effort !== null) {
    const known = EFFORTS.find((e) => e === effort);
    if (known === undefined) return null;
    out.effort = known;
  }
  return out;
}

/** What a view may ask for an automation: approve it here, approve and run it once, turn it off here. */
export type AutomationAct = "approve" | "run" | "revoke";

/** The acts, in the order of {@link AutomationAct}. */
export const AUTOMATION_ACTS = ["approve", "run", "revoke"] as const satisfies readonly AutomationAct[];

/**
 * The longest key of an automation (the panel's id), in characters (a string's `length`). The core
 * refuses a longer key at `automation.sync`, so every automation listed can be acted on.
 */
export const AUTOMATION_KEY_MAX = 200;
/** The longest hash an approval names, in characters (the core's is 64: a SHA-256 in hex). */
export const AUTOMATION_HASH_MAX = 128;

/**
 * The view asks the shell for one act on the automation `key` of its own plugin and workspace;
 * answered by a `result` of `id`. `hash`: what the panel showed (`AutomationState.hash`), for
 * `approve` and `run`; never with `revoke`.
 */
export interface AutomationMessage {
  t: "automation";
  id: number;
  act: AutomationAct;
  key: string;
  hash?: string;
}

/**
 * Why `approveAutomation`, `runAutomation` or `revokeAutomation` was refused by the shell
 * (`CallError.code`); a refusal of the core's keeps its own number (-32001: no such automation).
 */
export type AutomationErrorCode =
  /** A key or a hash that is not one, checked before anything is sent. */
  | "invalid"
  /** Not within the person's press in this view, or that press already did one act. */
  | "no-gesture"
  /** The view is drawn in no workspace. */
  | "no-workspace"
  /** The automation changed since the panel showed it: read its state again and show that. */
  | "changed-since-shown";

/** What `approveAutomation` answers: the automation's state now, approved. */
export interface AutomationApproved {
  state: AutomationState;
}

/** What `runAutomation` answers: the state now, and whether a run started (`false`: one was going already). */
export interface AutomationRun {
  state: AutomationState;
  started: boolean;
}

/** Why the act cannot be asked for; null when it can. */
export function automationProblem(act: unknown, key: unknown, hash: unknown): string | null {
  const known = AUTOMATION_ACTS.find((a) => a === act);
  if (known === undefined) return "automation: `act` must be approve, run or revoke.";
  if (typeof key !== "string" || key === "" || key.length > AUTOMATION_KEY_MAX) return `automation: \`key\` must be 1 to ${AUTOMATION_KEY_MAX} characters.`;
  if (known === "revoke") return hash === undefined ? null : "automation: a revoke names no hash.";
  if (typeof hash !== "string" || hash === "" || hash.length > AUTOMATION_HASH_MAX) return `automation: \`hash\` must be 1 to ${AUTOMATION_HASH_MAX} characters, as the automation's state gave it.`;
  return null;
}

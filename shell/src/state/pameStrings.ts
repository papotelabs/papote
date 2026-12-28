// The words of the agent chip (the person's agent, provider, model, effort and approval level), by
// key, in one place (the shell has no i18n layer yet: wiki, UI component guidelines, "What
// exists"). Agents', providers' and models' names are shown as they are.

import { catalogue } from "./catalog";

const EN = {
  // The approval levels: the segment, its one-line explanation (wiki: Core tools and cards › The
  // confirmation gate) and what the chip adds when it is not the default
  "approval.ask-every.label": "Ask every command",
  "approval.ask-every.line": "Papote asks before every command the Assistant runs.",
  "approval.ask-every.chip": "asks every command",
  "approval.ask-large.label": "Ask for shells",
  "approval.ask-large.line": "Papote asks once a turn before a shell or an interpreter runs (they can run any code); other granted programs run without asking.",
  "approval.ask-large.chip": "asks for shells",
  "approval.important-only.label": "Only most important",
  "approval.important-only.line": "Never asks, except before giving a plugin a large permission or letting a command reach a host.",
  "approval.important-only.chip": "",
  "approval.never.label": "Never ask",
  "approval.never.line": "Never asks: only a deny refuses.",
  "approval.never.chip": "never asks",
  "approval.own.line": "A level of your own: its rows are in Settings › Agents & models › Approval levels.",
  // The panel's line under Approval: a running turn takes a new level at its next action
  "approval.applies": "Applies at once, from the agent's next action.",
  // The panel's note while a turn runs and keeps some of a change until the next turn (state/nextTurn.ts)
  "nextTurn.note": "The running turn keeps its {fields}: this change applies from the next turn.",
  "nextTurn.agent": "agent",
  "nextTurn.provider": "provider",
  "nextTurn.model": "model",
  "nextTurn.effort": "effort",
  // The filter above a long list of agents, and its empty result
  "agents.filter": "Filter agents",
  "agents.none": "No agent matches",
  // The panel's note once the conversation has messages
  "cache.note": "Changing this makes the next model call, in the running turn or the next, reread the conversation at full price.",
  // The chip's tooltip and accessible name
  "chip.title": "{agent} · {provider} {model}",
  "chip.titleEffort": "{agent} · {provider} {model} · {effort}",
  "chip.noEffort": "no effort setting",
  "effort.noneModel": "This model has no effort setting.",
  // The effort levels, wherever one is shown (pame.ts `effortLabel`)
  "effort.low": "Low",
  "effort.medium": "Medium",
  "effort.high": "High",
  "effort.max": "Max",
  // An effort picker's empty option, naming the level it then runs at
  "effort.notSet": "Not set ({effort})",
  "effort.notSetUnknown": "Not set",
  // A model left to the provider (Claude Code's plan model) before any run named it
  "model.plan": "{provider}'s plan model",
} as const;

export type PameKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const pm = catalogue(EN).t;

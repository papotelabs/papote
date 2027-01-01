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
  // The panel's columns (wide) or steps (narrow), and the foot's labels
  "panel.agent": "Agent",
  "panel.provider": "Provider",
  "panel.model": "Model",
  "panel.effort": "Effort",
  "panel.approval": "Approval",
  "panel.back": "Back to the summary",
  "panel.open.agent": "Agent: {value}. Change",
  "panel.open.provider": "Provider: {value}. Change",
  "panel.open.model": "Model: {value}. Change",
  // The search above the agents, its groups and its empty result
  "agents.filter": "Search agents",
  "agents.none": "No agent matches",
  "agents.recent": "Recently used",
  "agents.all": "All agents · A to Z",
  "agents.outside": "Outside a workspace, the Assistant is the only agent.",
  // The Provider column: those set up, then one line for the others
  "providers.setUp": "Set up",
  "providers.notSetUp.one": "{count} not set up",
  "providers.notSetUp.other": "{count} not set up",
  "providers.setUpLink": "Set up ›",
  "providers.setUpLabel": "Set up providers in Settings › Agents & models › Providers",
  // The Model column
  "models.count.one": "{count} model",
  "models.count.other": "{count} models",
  "models.filter": "Search models",
  "models.none": "No model matches",
  "models.notOffered": "not offered",
  "models.gone": "The provider no longer offers this model: it keeps it until you choose another.",
  "models.providerGone": "This provider is no longer configured: choose another.",
  // The link to the workspace's defaults, and what stands for it outside any workspace
  "defaults.link": "Defaults: Settings › Agent defaults",
  "defaults.outside": "Outside a workspace, Papote's defaults apply.",
  "effort.maxHint": "Max: the most work per answer, and the costliest.",
  "effort.goneModel": "Not known for a model the provider no longer offers.",
  "approval.outside": "Commands run only in a workspace: this applies once the conversation is moved into one.",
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
  // The chip panel's first effort: none set, the model's own level, named
  "effort.auto": "Auto ({effort})",
  "effort.autoUnknown": "Auto",
  "effort.autoDetail": "No effort set: the model runs at its own level.",
  // A model left to the provider (Claude Code's plan model) before any run named it
  "model.plan": "{provider}'s plan model",
} as const;

export type PameKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const pm = catalogue(EN).t;

/** The text of a count's plural form (`models.count`: "1 model", "8 models"). */
export const pmCount = catalogue(EN).count;

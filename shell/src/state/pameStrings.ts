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
  "approval.important-only.line": "Commands never ask; Papote still asks before a plugin tool marked to confirm (a file write, a removal), a host the browser has not been allowed, and the Assistant's own confirmations.",
  "approval.important-only.chip": "",
  "approval.never.label": "Never ask",
  "approval.never.line": "Papote never asks anything: commands, plugin tools, browser hosts and the Assistant's confirmations all go ahead. Programs and paths not granted are still refused.",
  "approval.never.chip": "never asks",
  "approval.own.line": "A level of your own: its rows are in Settings › Agents & models › Approval levels.",
  // The chip's tooltip and accessible name
  "chip.title": "{agent} · {provider} {model}",
  "chip.titleEffort": "{agent} · {provider} {model} · {effort}",
  "chip.noEffort": "no effort",
  // An effort picker's empty option, naming the level it then runs at
  "effort.notSet": "Not set ({effort})",
  "effort.notSetUnknown": "Not set",
  // A model left to the provider (Claude Code's plan model) before any run named it
  "model.plan": "{provider}'s plan model",
} as const;

export type PameKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const pm = catalogue(EN).t;

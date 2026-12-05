// The words of Settings › Agents (ui/settings/Agents.tsx and its rows), by key, in one place (the
// shell has no i18n layer yet: wiki, UI component guidelines, "What exists"). Nothing is
// concatenated; a count picks its plural form by the locale's rules (catalog.ts).

import { fill, plural } from "./catalog";

const EN = {
  "title": "Agents",
  "intro": "Agents are Markdown files. Edit them in the Files tab; this page sets the defaults {workspace} uses.",
  "order.label": "Which model runs",
  "order.lead": "Which model runs:",
  "order.conversation": "the conversation's choice",
  "order.page": "this page's default",
  "order.file": "the agent's file",
  "order.launch": "Papote's default",
  "caption": "Change any of them for one conversation from the chip in its header.",
  "card.label": "Agents in {workspace}",
  "cols.agent": "Agent · from its file",
  "cols.default": "Default in {workspace}",
  "loading": "Loading the agents…",
  "error": "The agents could not be listed: {message}.",
  "retry": "Try again",
  "error.unknown": "unknown error",
  "empty": "No agent is available in this workspace.",
  "group.papote": "Papote",
  "group.papote.note": "Papote's own agent",
  "group.workspace": "This workspace",
  "group.workspace.folder": ".papote/agents/",
  "group.plugin.note": "lent by this plugin, named {plugin}.<name>",
  "source.papote": "Papote",
  "source.plugin": "in {plugin}'s folder",
  "showMe": "Show me",
  "showMe.title": "Open {path} in the Files tab",
  "showMe.failed": "{path} could not be opened: {message}",
  "showMe.noAnswer": "Papote gave no answer",
  "showMe.badRoute": "its address {route} is not one Papote opens",
  "showMe.noOwner": "no plugin here opens files; add Files",
  "customize": "Customize",
  "customize.title": "Copy it to {path} and open that in the Files tab; the copy then replaces it in this workspace",
  "override.title": "Open {path}, which replaces the original in this workspace",
  "override.by": "replaced here by {path}",
  "override.problem": "Its override {path} does not load, so the original runs:",
  "copyPath": "Copy {path}",
  "copied": "{path} copied",
  "copyFailed": "{path} could not be copied",
  "k.model": "Model",
  "k.effort": "Effort",
  "k.tools": "Tools",
  "k.runs": "New conversations run on",
  "inherits": "inherits",
  "tier.fast": "fast",
  "tier.balanced": "balanced",
  "tier.best": "best",
  "exact": "{provider}/{model}",
  "tools.all": "every tool in {workspace}",
  "tools.none": "none but ask, confirm and notify",
  "tools.not": "not {tools}",
  "tools.withNot": "{tools} · not {denied}",
  "warn.toggle.one": "⚠ {count} ignored",
  "warn.toggle.other": "⚠ {count} ignored",
  "warn.title.one": "{count} thing in its file was ignored",
  "warn.title.other": "{count} things in its file were ignored",
  "warn.key": "ignored: not a field Papote knows.",
  "warn.tool": "has no equivalent in Papote, ignored.",
  "warn.model": "model “{model}” ignored: write a tier or provider/model.",
  "tier.same": "asks for {asked} → {model}",
  "tier.standsIn": "{asked} isn't mapped on {provider}: uses {used}",
  "tier.none": "no tier mapped on {provider}: the file's model is skipped",
  "tier.map": "Map tiers in Providers & models › Tiers",
  "problem": "Not loaded:",
  "problem.field": "Not loaded ({field}):",
  "notSet": "Not set",
  "max": "max (costliest)",
  "unavailableValue": "{value} (unavailable)",
  "provider": "Provider",
  "model": "Model",
  "effort": "Effort",
  "provider.aria": "Default provider for {agent} in {workspace}",
  "model.aria": "Default model for {agent} in {workspace}",
  "effort.aria": "Default effort for {agent} in {workspace}",
  "approval": "Approval",
  "approval.aria": "Default approval for new {agent} conversations in {workspace}",
  "approval.notSet": "Not set (ask for shells)",
  "approval.title": "When a new conversation asks before running a command; each conversation can change it in the agent chip",
  "model.noProvider": "Choose a provider first",
  "model.notSet": "Not set: the provider's default model",
  "effort.none": "The model it runs on takes no effort",
  "defaultUnavailable": "⚠ This default names a provider or model that is no longer available, so new conversations skip it. Choose another, or reset it.",
  "reset": "Reset",
  "reset.aria": "Reset the default for {agent} in {workspace}",
} as const;

export type AgentStringKey = keyof typeof EN;

/** The page's string `key`, filled with `values`. */
export function at(key: AgentStringKey, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}

/** The ignored-things toggle's text or name, by how many there are. */
export function atCount(base: "warn.toggle" | "warn.title", count: number): string {
  return plural(EN, base, count);
}

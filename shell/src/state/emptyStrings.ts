// The words of the empty states (ui/brand/EmptyState.tsx and the screens that use it) and of the
// tangram figures they show, by key, in one place: the shell has no i18n layer yet (wiki, UI
// component guidelines, "What exists"). Nothing is concatenated.

import { fill } from "./catalog";

const EN = {
  "figure.cat": "A sitting cat, waiting",
  "figure.house": "An empty house",
  "figure.arrow": "An arrow pointing at the button",
  "figure.fish": "A fish that got away",
  "figure.swan": "A swan gliding",
  "figure.slip": "The tangram square with one piece fallen out",

  "conversations.title": "No conversations yet",
  "conversations.titleIn": "No conversations in {name} yet",
  "conversations.line": "Ask the Assistant anything, or pick an agent to start with.",
  "conversations.lineOutside": "Ask the Assistant anything: about Papote, or to set up a workspace.",
  "conversations.new": "New conversation",
  "conversations.error": "The conversations could not be listed",
  "conversations.none": "No conversation open",
  "conversations.noneLine": "Pick one in the list, or start one with ＋ New.",

  "work.noPlugins": "Nobody lives here yet",
  "work.noPluginsLine": "{name} has no plugins. Add one to move in: its tabs and panes appear here. Until then, talk to the Assistant.",
  "work.noTabs": "No tab here yet",
  "work.noTabsLine": "None of {name}'s plugins lends a tab. Add one that does, or talk to the Assistant.",
  "work.browse": "Browse plugins",
  "work.ask": "Ask the Assistant",
  "work.error": "This workspace's plugins could not be listed",

  "home.firstTitle": "Start here",
  "home.firstLine": "A workspace is a place for one part of your life, with its own tools and agents: meals, a budget, a garden.",
  "home.firstAction": "Create your first workspace",
  "home.error": "Your workspaces could not be listed",

  "activity.empty": "No plugin has reached anything yet",
  "activity.filtered": "No entry matches these filters",
  "activity.showAll": "Show all",
} as const;

export type EmptyStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export function et(key: EmptyStringKey, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}

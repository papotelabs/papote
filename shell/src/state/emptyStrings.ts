// The words of the empty states (ui/brand/EmptyState.tsx and the screens that use it) and of the
// tangram figures they show, by key, in one place: the shell has no i18n layer yet (wiki, UI
// component guidelines, "What exists"). Nothing is concatenated.

import { catalogue } from "./catalog";
import { withoutTrailingDots } from "./trailingDots";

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
  // `{new}` is the list's button, drawn as one piece that never splits (`conversations.noneNew`).
  "conversations.noneLine": "Pick one in the list, or start one with {new}.",
  "conversations.noneNew": "＋ New",

  // An address that names nothing (ui/brand/NotFound.tsx), and a read that failed.
  "notFound.home": "Go to Home",
  "notFound.workspace": "There is no workspace “{slug}”",
  "notFound.workspaceLine": "It may have been deleted, or the address is mistyped.",
  "notFound.address": "Nothing lives at this address",
  "notFound.addressLine": "The address may be mistyped.",
  "notFound.conversation": "This conversation does not exist",
  "notFound.conversationLine": "It may have been deleted, or the address is mistyped.",
  "notFound.tab": "There is no tab “{tab}” in this workspace",
  "notFound.tabLine": "Its plugin may have been removed, or the address is mistyped.",
  "notFound.firstTab": "Go to its first tab",
  "notFound.list": "Back to the list",
  "failed.workspace": "This workspace could not be opened: {error}.",
  // The failed workspace page's level-one heading, read by screen readers alone (WorkspaceView.tsx).
  "failed.workspaceHeading": "Workspace “{slug}”",
  "failed.conversation": "This conversation could not be opened: {error}.",
  "failed.unknown": "unknown error",
  // A page loaded when first opened (ui/frame/PageBoundary.tsx): its module did not load, or it threw while drawn.
  "failed.page": "{page} could not be loaded: {error}.",
  "failed.pageDrawn": "{page} stopped with an error: {error}.",
  "failed.reload": "Reload",
  "failed.reloadTitle": "Loads the window again",
  "page.settings": "Settings",

  "work.noPlugins": "Nobody lives here yet",
  "work.noPluginsLine": "{name} has no plugins. Add one to move in: its tabs and panes appear here. Until then, talk to the Assistant.",
  "work.noTabs": "No tab here yet",
  "work.noTabsLine": "None of {name}'s plugins lends a tab. Add one that does, or talk to the Assistant.",
  "work.browse": "Browse plugins",
  "work.ask": "Ask the Assistant",
  "work.error": "This workspace's plugins could not be listed",

  "home.workspacesLine": "Each one has its own plugins, conversations and settings.",
  "home.firstTitle": "Start here",
  "home.firstLine": "A workspace is a place for one part of your life, with its own tools and agents: meals, a budget, a garden.",
  "home.firstAction": "Create your first workspace",
  "home.error": "Your workspaces could not be listed",

  "activity.empty": "No plugin has reached anything yet",
  "activity.filtered": "No entry matches these filters",
  "activity.showAll": "Show all",
} as const;

export type EmptyStringKey = keyof typeof EN;

const strings = catalogue(EN);

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const et = strings.t;
/** The text of `key` before and after its `{slot}`, for an element drawn there. */
export const etAround = strings.around;

/** A read that failed, in words: `key`'s sentence with the reason, ended by one full stop. */
export function failedLine(key: "failed.workspace" | "failed.conversation", error: string | null): string {
  return et(key, { error: withoutTrailingDots(error ?? et("failed.unknown")) });
}

/** A page that failed, in words: not loaded (`loaded: false`) or stopped while drawn, with the reason. */
export function pageFailedLine(page: string, loaded: boolean, error: string | null): string {
  return et(loaded ? "failed.pageDrawn" : "failed.page", { page, error: withoutTrailingDots(error ?? et("failed.unknown")) });
}

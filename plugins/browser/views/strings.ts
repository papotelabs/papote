// The Browser tab's words, by key (wiki: UI component guidelines › 1. Text: i18n). English only
// until Papote gives plugins catalogues: a locale without its own falls back to `en`. Addresses,
// titles and the core's messages are data, shown as they are.

import { fillerFor, supported } from "@papote/plugin/view";

const EN = {
  address: "Address",
  placeholder: "Search or type an address: localhost:5173, docs.rs…",
  back: "Back",
  forward: "Forward",
  reload: "Reload",
  stop: "Stop",
  retry: "Retry",
  bar: "Page actions",
  more: "More actions",
  page: "The page of the active tab",
  agentPage: "An agent's page in the browser, watched",
  loading: "Loading",
  linkAsks: "A link asks to open the address in the bar, signed in as you. Check it, then press Enter to open it.",
  noAgentPage: "That agent has no open page now.",
  tabsFailed: "The tabs could not be read: {reason}",
  // The tab strip.
  tabs: "Browser tabs",
  newTabButton: "New tab",
  newTab: "New tab",
  agentTabTitle: "An agent's page",
  openedBy: "Opened by an agent: {name}",
  sharedRead: "Shared with {name}, read only",
  sharedControl: "{name} can control this tab",
  // The tab's menu (right-click, and the toolbar's menu).
  menu: "Tab actions",
  mReload: "Reload",
  mDuplicate: "Duplicate",
  mShare: "Share with an agent…",
  mStopShare: "Stop sharing",
  mClose: "Close",
  mCloseOthers: "Close other tabs",
  // The address bar's site mark.
  siteLocal: "Local",
  siteSecure: "Secure",
  siteInsecure: "Not secure",
  siteNone: "No page",
  chipRead: "Shared · read only",
  chipControl: "{name} · control",
  chipLabel: "Who may use this tab",
  // The banner under the toolbar.
  bannerReadTitle: "Shared with {name}",
  bannerRead: "{name} sees this page, read only, {duration}. It cannot click or type.",
  bannerControlTitle: "{name} can control this page",
  bannerControl: "On {site}, {duration}. You can keep using the page: your clicks and keys are never blocked.",
  bannerAgentTitle: "{name}'s page",
  bannerAgent: "An agent opened this page. You watch it; the agent drives it.",
  untilStopped: "until you stop sharing",
  thisTurn: "for this turn",
  allowControl: "Allow control",
  stopSharing: "Stop sharing",
  // The new-tab page.
  ntTitle: "Papote Browser",
  ntSearch: "Search or type an address",
  ntRecent: "Recent sites",
  ntNoRecent: "The sites you open appear here.",
  ntAgents: "Agents' pages are always open as tabs, with a robot badge.",
  // The share dialog.
  shTitle: "Share this tab with an agent",
  shSub: "The agent works in this same tab, the one you see.",
  shConversation: "Agent and conversation",
  shChoose: "Choose a conversation",
  shNone: "No conversation to share with yet. A conversation shows up here once its agent has a browser page.",
  shAccess: "Access",
  shRead: "Read only",
  shReadDetail: "Sees the page, its text and screenshots. Cannot click or type.",
  shControl: "Control",
  shControlDetail: "Also clicks, types and navigates. You can keep using the page at the same time.",
  shDuration: "For how long",
  shUntil: "Until I stop sharing",
  shTurn: "This turn only",
  shProfile: "The tab uses your signed-in browser profile: the agent sees what you see.",
  shSubmitRead: "Share read only",
  shSubmitControl: "Share with control",
  shCancel: "Cancel",
  // A conversation whose title is unknown (or still empty): its id's last characters tell them apart.
  conversationFallback: "Untitled conversation (…{id})",
  // Why the dialog has no titles: the backend could not list the conversations.
  shNamesDenied: "Conversation titles can't be read: the Browser plugin lacks the permission to list conversations. Grant `capability:conversations.read` in the plugin's settings.",
  shNamesFailed: "Conversation titles can't be read right now: {reason}",
} as const;

export type Key = keyof typeof EN;

export interface Words {
  t(key: Key, values?: Readonly<Record<string, string | number>>): string;
}

export function words(locale: string): Words {
  const fill = fillerFor(supported(locale));
  return { t: (key, values = {}) => fill(EN[key], values) };
}

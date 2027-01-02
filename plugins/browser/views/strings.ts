// The Browser tab's words, by key (wiki: UI component guidelines › 1. Text: i18n). English only
// until Papote gives plugins catalogues: a locale without its own falls back to `en`. Addresses,
// titles and the core's messages are data, shown as they are.

import { fillerFor, supported } from "@papote/plugin/view";

const EN = {
  address: "Address",
  placeholder: "Type an address: localhost:5173, docs.rs…",
  back: "Back",
  forward: "Forward",
  reload: "Reload",
  stop: "Stop",
  retry: "Retry",
  dismiss: "Dismiss",
  bar: "Page actions",
  more: "More actions",
  page: "The page of the active tab",
  agentPage: "An agent's page in the browser, watched",
  loading: "Loading",
  linkAsks: "A link asks to open the address in the bar, signed in as you. Check it, then press Enter to open it.",
  addrNotAddress: "“{text}” is not an address: type an address such as example.com.",
  addrScheme: "This kind of address does not open in the Browser tab: only http and https addresses do.",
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
  // A tab shared with several conversations: its mark is a count, its name says each share.
  sharedMany: "Shared with {count} conversations: {list}",
  sharedManyControl: "{name}, control",
  sharedManyRead: "{name}, read only",
  // The tab's menu (right-click, and the toolbar's menu).
  menu: "Tab actions",
  mReload: "Reload",
  mDuplicate: "Duplicate",
  mShare: "Share with an agent…",
  mStopShare: "Stop sharing",
  mClose: "Close",
  // Closes the person's other tabs only: the agents' pages stay, and an agent's page has it off.
  mCloseOthers: "Close your other tabs",
  // The address bar's site mark.
  siteLocal: "Local",
  siteSecure: "Secure",
  siteInsecure: "Not secure",
  siteNone: "No page",
  // A page whose certificate failed: never "Secure".
  siteCertificate: "Certificate not valid",
  // The share chip names each conversation with its level.
  chipRead: "{name} · read only",
  chipControl: "{name} · control",
  chipLabel: "Who may use this tab",
  // The banner under the toolbar.
  bannerReadTitle: "Shared with {name}",
  bannerRead: "{name} sees this page, read only, {duration}. It cannot click or type.",
  bannerReadMany: "{names} see this page, read only. They cannot click or type.",
  bannerControlTitle: "{name} can control this page",
  bannerControl: "On {site}, {duration}. You can keep using the page: your clicks and keys are never blocked.",
  bannerAlsoRead: "{names} can also see it, read only.",
  bannerAgentTitle: "{name}'s page",
  bannerAgent: "An agent opened this page. You watch it; the agent drives it.",
  untilStopped: "until you stop sharing",
  thisTurn: "for this turn",
  // The banner's buttons say whom they act for.
  allowControlFor: "Allow {name} to control",
  stopSharingWith: "Stop sharing with {name}",
  stopSharingBoth: "Stop sharing with both conversations",
  stopSharingAll: "Stop sharing with all {count} conversations",
  // The new-tab page.
  ntTitle: "New tab",
  ntText: "Type an address in the bar above, or choose a recent site.",
  ntRecent: "Recent sites",
  ntNoRecent: "Type an address in the bar above. The sites you open appear here.",
  ntUnread: "Type an address in the bar above. The recent sites could not be read just now: they are read again shortly.",
  ntRemove: "Remove {host}",
  ntAgents: "Agents' pages are always open as tabs, with a robot badge.",
  // A page that did not load (loadError.ts): what happened, then what to do; the engine's code is a detail.
  errTitle: "This page did not load",
  errRefused: "{host} refused the connection. Check that its server is running.",
  errNoSite: "No site answers at {host}. Check the address for a typing mistake.",
  errTimeout: "{host} took too long to answer. It may be busy or down: retry in a moment.",
  errOffline: "This computer is not connected to the internet. Check the connection, then retry.",
  errCertificate: "{host} could not prove it is the real site, so the page was not opened. Check the address.",
  errPort: "{host} uses a port that browsers do not open, because other services use it. Serve the page on another port.",
  errBlocked: "Papote blocked {host}: an agent's page opens only local addresses and the hosts listed in the Browser plugin's setting “Other hosts agents may open”. Add the host there to allow it.",
  errBlockedLink: "Open the Browser plugin's settings",
  errOther: "{host} could not be reached. Check the address, then retry.",
  errThisSite: "This site",
  errCode: "Error code: {code}",
  // The share dialog.
  shTitle: "Share this tab with an agent",
  // Which tab: its title (page content) and host, then whether it is the one shown.
  shTab: "Tab: {title}, at {host}",
  shTabHost: "Tab at {host}",
  shSub: "The agent works in this same tab, the one you see.",
  shSubOther: "The agent works in this same tab, not a copy. It is one of your tabs, not the one shown now.",
  // The tab went to another host while the dialog was open: nothing was shared.
  shMoved: "This tab is now at {host}, no longer {was}. Check it, then press Share again to share it at {host}.",
  shStale: "The tab could not be checked just now. Press Share again.",
  shConversation: "Agent and conversation",
  shChoose: "Choose a conversation",
  shNone: "No conversation to share with yet. Start a conversation in this workspace, then share the tab with it.",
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
  // Sharing with control a tab another conversation controls (the core refuses it: one controller at a time).
  shControlled: "{name} controls this tab. Stop its share first, or share read only.",
  shControlledUnknown: "Another conversation controls this tab. Stop its share first, or share read only.",
  // A conversation listed with an empty title, one not listed (its title unknown), and two with the
  // same title: the id's last characters tell them apart.
  conversationFallback: "Untitled conversation (…{id})",
  conversationUnknown: "Conversation …{id}",
  conversationSame: "{title} (…{id})",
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

// The words of Settings › Experimental (mockup settings-experimental) and of the note left where a
// flag that is off hides something (mockups settings-general's `#xp-upd-off`, settings-marketplace's
// `.xr-off`), by key, in one place (the shell has no i18n layer yet: wiki, UI component guidelines,
// "What exists"). `{link}` marks where a link is drawn: the views split the sentence there.

import { catalogue } from "./catalog";

const EN = {
  "page.scopeTitle": "Applies to this Papote on this computer, every workspace",
  "page.lede":
    "Features that are not finished. They may change or go away in a later version. Updates is on unless you turn it off; the others stay off until you turn them on here. A choice applies to the whole of Papote on this computer, in every workspace.",
  // The page's title, whichever flags are on; the side list's short form is settingsViewStrings.ts's "Features".
  "page.title": "Experimental features",
  // The card's name for assistive software: the title above already names it on screen.
  "list.title": "Features",
  "list.loading": "Reading the experimental features…",
  "list.failed": "The experimental features could not be read: {message}",
  "list.retry": "Try again",
  "remoteMarketplace.label": "Remote marketplace",
  "remoteMarketplace.hint":
    "Browse and install plugins from remote sources: plugin sources, their listings, and Add a source. Off, {link} lists only the plugins installed and those on this computer.",
  "remoteMarketplace.link": "Marketplace",
  "updates.label": "Updates",
  "updates.hint": "Check for updates to Papote and to the plugins installed from sources, with or without Remote marketplace. Off, Papote never checks and raises no update notice.",
  "experimentalPlugins.label": "Experimental plugins",
  "experimentalPlugins.hint":
    "Show the plugins their authors mark as experimental in the {link}, with an Experimental badge. Off, they are hidden there; a plugin already added to a workspace stays added.",
  "experimentalPlugins.badge": "Experimental",
  "experimentalPlugins.badgeTitle": "Its author marks this plugin as experimental: it may change or break.",
  "mcpServers.label": "MCP servers",
  "mcpServers.hint": "Links to outside MCP servers, whose tools agents can use. While off, the saved servers stay but are not connected.",
  // Under the hint, always there so the row keeps its height: the link while on, plain words while off.
  "mcpServers.now": "Now in the list: {link}",
  "mcpServers.later": "Listed when on: {link}",
  "mcpServers.link": "Experimental › MCP servers",
  "connectedAccounts.label": "Connected accounts",
  "connectedAccounts.hint": "Sign in to Google, Microsoft or Meta once, then let plugins use the account. While off, the saved accounts stay but no plugin can use them.",
  "connectedAccounts.now": "Now in the list: {link}",
  "connectedAccounts.later": "Listed when on: {link}",
  "connectedAccounts.link": "Security › Connected accounts",
  "remoteBackend.label": "Remote backend",
  "remoteBackend.hint": "Run Papote's backend on another machine or in a container, and reach it from this app or a browser. The app connects to it after a restart.",
  "set.failedOn": "{name} could not be turned on: {message}",
  "set.failedOff": "{name} could not be turned off: {message}",
  // The notes where a flag hides something
  "off.link": "Experimental",
  "off.remote": "Remote sources are an experimental feature. Turn them on in {link}.",
  "off.updates": "Updates are an experimental feature. Turn them on in {link}.",
  "off.mcpServers": "MCP servers are an experimental feature. The saved servers are kept but not connected. Turn them on in {link}.",
  "off.connectedAccounts": "Connected accounts are an experimental feature. The saved accounts are kept. Turn them on in {link}.",
  "off.version": "Papote {version} · {channel} channel",
  "off.versionOnly": "Papote {version}",
  "off.updatesVersion": "{version}. Updates are an experimental feature. Turn them on in {link}.",
} as const;

export type ExperimentalKey = keyof typeof EN;

/** The English of `key`, its placeholders filled from `values`. */
export const xp = catalogue(EN).t;

/** A sentence split around its `{link}`: the text before, and after (absent when it has none). */
export function aroundLink(text: string): { before: string; after: string | undefined } {
  const [before = "", after] = text.split("{link}");
  return { before, after };
}

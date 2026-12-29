// The words of Settings › Marketplace's browsing that name sources (the source filter, the count
// line, the problem notices, a card's source lines), by key, in one place
// (the shell has no i18n layer yet: wiki, UI component guidelines, "What exists"). Sources' and
// plugins' names, versions and ranges are shown as they are.

import { fill, plural } from "./catalog";

const EN = {
  // The source filter
  "filter.label": "Source",
  "filter.all": "All sources",
  "filter.saved": "Saved sources",
  "filter.notSaved": "Not saved: where a plugin came from",
  "filter.local": "Local folders",
  "filter.file": "From a file",
  "filter.recovered": "Recovered",
  "filter.unreachable": "{name} (unreachable)",
  "filter.expired": "{name} (expired)",
  "filter.untrusted": "{name} (refused)",
  "filter.off": "{name} (off)",
  "filter.not-configured": "{name} (not configured)",
  // The sort
  "sort.label": "Sort",
  "sort.relevance": "Relevance",
  "sort.recent": "Recently updated",
  "sort.name": "Name",
  "sorted.relevance": "sorted by relevance",
  "sorted.recent": "sorted by recently updated",
  "sorted.name": "sorted by name",
  // Groups as the count line names them
  "group.local": "local folders",
  "group.file": "from a file",
  "group.recovered": "recovered",
  "group.count": "{name} {count}",
  // The count line
  "count.line.one": "{plugins} from {count} source",
  "count.line.other": "{plugins} from {count} sources",
  // Remote marketplace off (Settings › Experimental): no source is read
  "count.local": "{plugins} installed or on this computer",
  "count.searchFrom.one": "in name, description, category, publisher and keywords · from {count} source",
  "count.searchFrom.other": "in name, description, category, publisher and keywords · from {count} sources",
  // The notices of a source with a problem
  "notice.unreachable.lead": "{name} is unreachable",
  "notice.unreachableSince.lead": "{name} is unreachable since {since}",
  "notice.unreachable.rest": ": its plugins are not listed, except those already installed.",
  "notice.expired.lead": "{name}'s signatures have expired",
  "notice.expiredOn.lead": "{name}'s signatures expired on {date}",
  "notice.expired.rest": ", so its plugins are not listed and nothing can be installed or updated from it until its publisher renews them. Those already installed keep running.",
  "notice.untrusted.lead": "{name} was refused: its signatures do not verify.",
  "notice.untrusted.rest": " Its plugins are not listed and nothing can be installed or updated from it until it verifies again or you remove it. Those already installed keep running.",
  "notice.link": "Sources in Advanced",
  "notice.listFailed": "The sources' plugins could not be listed: {message}",
  "notice.retry": "Try again",
  // The empty search
  "empty.searched": "Searched {sources}.",
  "empty.skipped": "{reasons}: change which sources are searched in",
  "empty.why.unreachable": "{name} is unreachable",
  "empty.why.expired": "{name} has expired signatures",
  "empty.why.untrusted": "{name} was refused",
  "empty.why.off": "{name} is turned off",
  "empty.change": "Change which sources are searched in",
  "empty.none": "No plugin is in Papote's plugin folders, and no source lists one.",
  "empty.noneTitle": "No plugin found",
  "empty.filtersTitle": "No plugin matches these filters",
  "empty.searchTitle": "No plugin matches “{query}”",
  "empty.sourcesLink": "Advanced › Sources",
  "empty.added.title": "No plugin is added to {workspace} yet",
  "empty.added.body": "Add one from the marketplace; it shows here once added.",
  "empty.added.browse": "Browse the marketplace",
  // The page's head (MarketplaceHead.tsx)
  "head.scopeTitle": "Applies to this Papote, every workspace",
  "head.intro": "Plugins from every source this Papote trusts, for any of its workspaces.",
  "head.toAdded": "This workspace's plugins ›",
  "head.addedTitle": "This workspace's plugins",
  "head.addedIntro": "The plugins added to {workspace}, from the Marketplace.",
  "head.toAll": "Browse the marketplace ›",
  // Adding or removing a plugin (PluginChangeDialog.tsx)
  "change.addTitle": "Add {name} to {workspace}?",
  "change.removeTitle": "Remove {name} from {workspace}?",
  "change.removeBody": "Its process stops in {workspace}, and its tabs, status items, cards and tools leave it. Its cards already in conversations show as plain text. Adding it again asks for its permissions again.",
  "change.reading": "Reading what {name} asks for…",
  "change.retry": "Try again",
  "change.addBody": "Adding it grants what is ticked below at once, in {workspace} only. What you leave unticked is asked for, or refused, by the agent's approval level when a tool needs it.",
  "change.requires": " It also adds {plugins}, which it requires.",
  "change.addedWith": "added with it",
  "change.cancel": "Cancel",
  "change.add": "Add {name}",
  "change.remove": "Remove",
  // The page's search, filters and states
  "search.region": "Search and filters",
  "search.label": "Search the marketplace",
  "search.labelAdded": "Search this workspace's plugins",
  "search.placeholder": "Search plugins",
  "search.clear": "Clear search",
  "search.clearFilters": "Clear filters",
  "search.clearAll": "Clear search and filters",
  "category.label": "Category",
  "category.all": "All",
  "list.error": "The plugins could not be listed: {message}",
  "list.loading": "Loading the plugins…",
  "count.added": "{plugins} added to {workspace}",
  "count.matches": "{matches} “{query}”",
  "count.breakdown": "{groups} · {sorted}",
  // A card's and a store page's source lines
  "card.version": "v{version}",
  "card.fromLocal": "Local folder",
  "card.fromFile": "from {file}",
  "card.fromInstalled": "installed",
  "card.alsoIn": "Also in {offers}",
  "card.alsoInTitle": "Installed from {source}, so it updates from there only: another source's copy is never an update",
  "card.alsoInNew": "Another source offers it too: the one higher in Advanced › Sources is shown",
  "card.offer": "{source} {version}",
  "card.availableFrom": "Also available from {source} {version}",
  "card.availableFromTitle": "A source never replaces a plugin installed from a file on its own, nor lists it in the updates",
  "card.needs": "needs Papote {range}",
  "card.needsTitle": "This version does not fit this Papote ({range}), so it cannot be added",
  "card.incompatible": "does not fit this Papote",
  "card.notInstalled": "Not installed",
  "card.installed": "✓ Installed",
  "card.update": "Update · {version}",
  "card.stale.unreachable": "source unreachable",
  "card.stale.expired": "source expired",
  "card.stale.untrusted": "source refused",
  "card.stale.gone": "its source is off",
  "card.addTo": "Add to {workspace}…",
  "card.addToLabel": "Add {name} to {workspace}",
  "card.remove": "Remove…",
  "card.removeLabel": "Remove {name} from {workspace}",
  "card.by": "by {publisher}",
  "card.reviewed": "Reviewed by Papote",
  "card.reviewedTitle": "The Papote team read this plugin's code before adding it to the catalogue",
  "card.noDescription": "No description.",
  "card.refusedManifest": "Its plugin.json was refused.",
  "card.refused": "refused",
  "card.notLoaded": "not loaded",
  "card.added": "✓ Added",
  "card.addedTo": "to {workspace}",
  "card.failedIn": "failed in {workspace}",
  "card.notAdded": "Not added to {workspace}",
  "card.open": "Open",
  "card.openLabel": "Open {name}",
  "card.badgeTitle": "{source}'s badge: every plugin from that source shows it",
  "card.noBadgeTitle": "{source} grants no badge: its name is shown instead",
  "card.papoteTitle": "The Papote catalogue's badge: every plugin from a source with its root shows it",
  // The store page
  "store.published": "Published",
  "store.updates": "Updates",
  "store.updatesFrom": "From {source} only",
  "store.updatesFile": "None: installed from a file",
  "store.alsoIn": "Also in",
  "store.signature": "Signature",
  "store.signatureKey": "{source}'s key · {fingerprint}",
} as const;

export type MarketKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values` (numbers in the locale). */
export function mx(key: MarketKey, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}

/** A key with `.one` and `.other` forms, by `count`'s plural form. */
export function mxCount(
  base: "count.line" | "count.searchFrom",
  count: number,
  values: Record<string, string | number> = {},
): string {
  return plural(EN, base, count, values);
}

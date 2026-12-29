// The words of plugin updates (wiki: Updates and distribution › Updates and the policy; mockup
// settings-marketplace's `.mk-strip` and the cards' Update): the Updates strip, Update and Review
// update, a withdrawn version, the Update all confirmation, the permission change of an update's
// confirmation, the toasts and the Settings list's count, by key, in one place (the shell has no
// i18n layer yet: wiki, UI component guidelines, "What exists"). Plugins' names and versions are
// shown as they are.

import { fill, plural } from "./catalog";

const EN = {
  // The strip above the cards
  "strip.label": "Updates",
  "strip.count.one": "{count} update",
  "strip.count.other": "{count} updates",
  "strip.item": "{name} {from} → {to}",
  "strip.security": "{item}, a security fix",
  "strip.yanked": "{item}, {from} withdrawn by its source",
  "strip.automatic": "{item}, applied by the update policy",
  "strip.from": "each from the source it was installed from",
  "strip.fromPlugins": "each plugin from the source it was installed from",
  // Papote itself, listed first (Updates and distribution › Papote updates)
  "strip.papote": "Papote {from} → {to}, installed last, restarts Papote",
  "strip.papoteAlone": "Papote {from} → {to}",
  "strip.papoteRestarts": "restarts Papote",
  "strip.pluginsUpToDate": "the plugins are up to date",
  "strip.papoteWorking": "Updating Papote…",
  "strip.review.one": "{names} adds a permission: review it on its card",
  "strip.review.other": "{names} add permissions: review each on its card",
  "strip.updateOne": "Update",
  "strip.updateBoth": "Update both",
  "strip.updateAll": "Update all",
  "strip.preparing": "Downloading {done} of {count}…",
  "strip.installing": "Updating {done} of {count}…",
  "strip.withdrawn": "{name} {version} was withdrawn by its source, with nothing newer to update to. It keeps running; remove it if you no longer trust it.",
  "strip.loadFailed": "The plugin updates could not be read: {message}",
  "strip.retry": "Try again",
  // A card and a store page
  "card.update": "Update",
  "card.updateTo": "Update to {version}",
  "card.review": "Review update",
  "card.updateLabel": "Update {name} to {version}",
  "card.reviewLabel": "Review update of {name} to {version}: it adds a permission",
  "card.reviewTitle": "This update asks for a permission {from} did not: it is never part of Update all",
  "card.downloading": "Downloading…",
  "card.withdrawn": "{version} withdrawn by its source",
  "card.withdrawnTitle": "Its source withdrew the version in use and offers nothing newer. It keeps running.",
  "card.yanked": "{version} withdrawn by its source",
  "card.yankedTitle": "Its source withdrew the version in use: the update replaces it",
  "card.security": "security fix",
  "card.failed": "{name} could not be updated: {message}",
  "card.details": "Details",
  // Update all's confirmation
  "all.title.one": "Update {count} plugin?",
  "all.title.other": "Update {count} plugins?",
  "all.titlePapote": "Update Papote?",
  "all.titleBoth.one": "Update Papote and {count} plugin?",
  "all.titleBoth.other": "Update Papote and {count} plugins?",
  "all.papote": "Papote {from} → {to}",
  "all.papoteLast": "{item} · installed last, restarts Papote",
  "all.papoteRestarts": "{item} · restarts Papote",
  "all.papoteLede": "It is downloaded first, then installed: Papote closes and opens again.",
  "all.ledePlugins": "The plugins, each from the source it was installed from, one after another. Each version replaced is kept: Undo puts them back.",
  "all.lede": "Each from the source it was installed from, one after another. Each version replaced is kept: Undo puts them back.",
  "all.none": "Nothing can be updated together:",
  "all.left": "Left out:",
  "all.leftReview": "{name} {to} adds a permission: review it on its card.",
  "all.leftRefused": "{name} {to}: {message}",
  "all.conflict": "it conflicts with {plugins}: review it on its card.",
  // The updates that add permissions, allowed in the confirmation
  "all.ask.one": "This one adds a permission: it is updated only if you allow it.",
  "all.ask.other": "These add permissions: each is updated only if you allow it.",
  "all.askTitle.one": "This update adds a permission",
  "all.askTitle.other": "These updates add permissions",
  "all.askLede.one": "It asks for what the version installed did not. Allow it below to update it here, or review it on its card.",
  "all.askLede.other": "Each asks for what the version installed did not. Allow those you trust below to update them together, or review each on its card.",
  "all.allow": "Allow",
  "all.allowLabel": "Allow {name} {to} and what it adds",
  "all.allowAll": "Allow all",
  "all.cancel": "Cancel",
  "all.close": "Close",
  "all.confirm.one": "Update",
  "all.confirm.other": "Update {count}",
  "all.confirmRestart": "Update and restart",
  // The permission change in an update's confirmation
  "diff.new": "new permission",
  "diff.added":"It asks for what {from} did not: {list}. Where it is added, this is asked before it runs with it.",
  "diff.removed": "It no longer asks for: {list}.",
  "diff.same": "It asks for the same permissions as {from}.",
  // Toasts
  "toast.updatedAll.one": "{count} plugin updated",
  "toast.updatedAll.other": "{count} plugins updated",
  "toast.updatedSome": "{done} updated; {name} failed: {message}",
  "toast.updatedSomeMany": "{done} updated; {count} failed. {failures}",
  "toast.failure": "{name}: {message}",
  "toast.failureSeparator": " · ",
  "toast.undoAll": "Undo",
  "toast.undone.one": "{count} update undone",
  "toast.undone.other": "{count} updates undone",
  "toast.papoteFailed": "Papote could not be updated: {message}",
  "toast.papoteWaits": "Papote {version} is downloaded: it installs and restarts once no conversation is working.",
  "toast.undoFailed": "Undo of {name} failed: {message}",
  "toast.view": "View",
  "toast.updateNow": "Update now",
  "notice.one": "{name} {version} is available",
  "notice.other": "{count} updates are available",
  "notice.security.one": "Security fix: {name} {version} is available",
  "notice.security.other": "{count} security fixes are available",
  "notice.withdrawn.one": "{name} {version}, in use, was withdrawn by its source",
  "notice.withdrawn.other": "{count} plugin versions in use were withdrawn by their sources",
  // The Settings list's count on Marketplace
  "nav.count.one": "{count} plugin update",
  "nav.count.other": "{count} plugin updates",
  // Advanced › Check for updates › On demand
  "chk.never": "Reads every source that is on again. No source has been checked yet.",
  "chk.last.zero": "Reads every source that is on again. Last checked {ago} · no update.",
  "chk.last.one": "Reads every source that is on again. Last checked {ago} · {count} update, listed above the plugins.",
  "chk.last.other": "Reads every source that is on again. Last checked {ago} · {count} updates, listed above the plugins.",
  // A source read, no update check yet: the time alone
  "chk.read": "Reads every source that is on again. Last checked {ago}.",
  // A source read since the update check: each with its own time
  "chk.later.zero": "Reads every source that is on again. Last checked {ago} · the update check {checked} found no update.",
  "chk.later.one": "Reads every source that is on again. Last checked {ago} · the update check {checked} found {count} update, listed above the plugins.",
  "chk.later.other": "Reads every source that is on again. Last checked {ago} · the update check {checked} found {count} updates, listed above the plugins.",
} as const;

export type UpdateKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values` (numbers in the locale). */
export function ux(key: UpdateKey, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}

/** A key with `.one` and `.other` forms, by `count`'s plural form. */
export function uxCount(
  base:
    | "strip.count"
    | "strip.review"
    | "all.title"
    | "all.titleBoth"
    | "all.ask"
    | "all.askTitle"
    | "all.askLede"
    | "all.confirm"
    | "toast.updatedAll"
    | "toast.undone"
    | "notice"
    | "notice.security"
    | "notice.withdrawn"
    | "nav.count"
    | "chk.last"
    | "chk.later",
  count: number,
  values: Record<string, string | number> = {},
): string {
  return plural(EN, base, count, values);
}

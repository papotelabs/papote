// The words of Papote's own update surfaces (the card's states, relative times, sizes, the
// install waiting for turns), by key, in one place (the shell has no i18n layer yet: wiki, UI
// component guidelines, "What exists").

import { catalogue } from "./catalog";

const EN = {
  "ago.now": "just now",
  "ago.minute.one": "{count} minute ago",
  "ago.minute.other": "{count} minutes ago",
  "ago.hour.one": "{count} hour ago",
  "ago.hour.other": "{count} hours ago",
  "ago.yesterday": "yesterday",
  "ago.day.one": "{count} day ago",
  "ago.day.other": "{count} days ago",
  "ago.date": "on {date}",
  "size.known": "{done} of {total} MB",
  "size.unknown": "{done} MB",
  "version": "Version {version} · {channel} channel",
  "error.default": "The update failed.",
  "error.notConfigured": "Updates are not set up in this build.",
  "error.unknown": "Papote could not do that.",
  "settings.hint": "{channel} channel, {check}, {install}",
  "settings.check.manual": "checks only when you ask",
  "settings.check.auto": "checks at start and daily",
  "settings.install.onQuit": "installs when you quit",
  "settings.install.ask": "asks before installing",
  "wait.one": "Installs when {count} conversation finishes",
  "wait.other": "Installs when {count} conversations finish",
  "wait.installing": "Installing…",
  "wait.unknown": "Waits: Papote cannot read the conversations of {workspaces}",
  "wait.unsure": "Installs when the running conversations finish",
  "running.one": "{count} conversation is running",
  "running.other": "{count} conversations are running",
  /** Named in the pre-flight when the workspace list itself could not be read. */
  "preflight.allWorkspaces": "your workspaces",
} as const;

/** The update surfaces' catalogue: `updateWords.t(key)`, `updateWords.count(base, n)`. */
export const updateWords = catalogue(EN);

/** `1 minute ago`, `3 days ago`. */
export function agoText(count: number, unit: "minute" | "hour" | "day"): string {
  return updateWords.count(`ago.${unit}`, count);
}

/** `Installs when 2 conversations finish`. */
export function installWaits(count: number): string {
  return updateWords.count("wait", count);
}

/** `1 conversation is running`, `3 conversations are running`. */
export function runningHeadingText(count: number): string {
  return updateWords.count("running", count);
}

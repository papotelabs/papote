// The words of the background tray at the end of the status bar, and the labels of the activities
// the shell declares itself. The shell has no i18n layer yet (wiki: UI component guidelines, "What
// exists"), so this is their English catalogue: named placeholders, counts by `Intl.PluralRules`,
// nothing concatenated in a component. An activity's own label and detail come from whoever
// declared it (the server's are English too).

import { catalogue } from "./catalog";

const EN = {
  // The tray's button: its accessible name, and the tip above the bar
  "tray.idle": "No background tasks",
  "tray.running.one": "{count} background task running",
  "tray.running.other": "{count} background tasks running",
  // One alone shows its own label beside the icon: the name starts with it, as a name holds what is shown
  "tray.running.only": "{label}: 1 background task running",
  "tray.from.idle": "Papote: no background tasks",
  "tray.from.running.one": "Papote: {count} background task running",
  "tray.from.running.other": "Papote: {count} background tasks running",
  // Beside the icon while several run: the start of the name
  "tray.short.one": "{count} background task",
  "tray.short.other": "{count} background tasks",
  // Said to a screen reader when the last one ends
  "tray.finished": "Background tasks finished",
  // The popover
  "pop.title": "Background tasks",
  "pop.empty": "Nothing is running in the background.",
  "pop.error": "The background tasks could not be listed: {error}",
  "pop.offline": "Not connected to Papote's backend: its background tasks are not known.",
  // A row
  "row.papote": "Papote",
  "row.meta": "{source} · {elapsed}",
  "row.metaLeft": "{source} · {elapsed} · about {left} left",
  "row.metaLate": "{source} · {elapsed} · taking longer than expected",
  "row.progress": "{label}: progress",
  "row.percent": "{percent}%",
  // What the shell declares itself
  "own.download": "Downloading Papote {version}",
  "own.detectProviders": "Detecting providers",
  "own.detectPrograms": "Looking for a plugin's programs",
  "own.install": "Installing a plugin",
} as const;

export type BackgroundStringKey = keyof typeof EN;

const words = catalogue(EN);

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const bg = words.t;

/** The text of `key` cut around its `{slot}`, the rest filled: what goes before and after an element drawn there. */
export const bgAround = words.around;

/** A counted text: `base.one` or `base.other` by the catalogue's plural rules, `{count}` filled. */
export function bgCount(base: "tray.running" | "tray.from.running" | "tray.short", count: number): string {
  return words.count(base, count);
}
